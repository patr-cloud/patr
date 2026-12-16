import { createMemo, createSignal, Show } from "solid-js";
import { FiChevronRight, FiExternalLink } from "solid-icons/fi";
import { GetContainerRepositoryInfoResponse } from "~/bindings";
import {
	Alert,
	CopyableField,
	CopyableFieldVariant,
	Input,
	InputDropdown,
	InputType,
	InputWithLabel,
	Link,
	LoadingSpinner,
	Tooltip,
} from "~/components";
import { formatRelativeTime, formatSize, formatDate, get } from "~/utils/func";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { useContainerTagsQuery } from "~/hooks/fetch";
import { REGISTRY_DOMAIN } from "~/utils/env";
import { MaybeAccessor } from "~/utils/types";
import { PullCommand } from "./registry-ui";

interface GeneralInfoProps {
	repoId: string;
	repositoryInfo: MaybeAccessor<GetContainerRepositoryInfoResponse | undefined>;
}

const General = (props: GeneralInfoProps) => {
	const [workspaceId] = useLastWorkspaceId();

	// The newest tags, unsearched, which the pull command defaults from. The
	// endpoint orders tags by when they were last updated, newest first.
	const latestTagsQuery = useContainerTagsQuery(
		() => props.repoId,
		() => ""
	);
	const [tagSearch, setTagSearch] = createSignal("");
	// When the search is empty this shares the query above, so it's one request.
	const searchedTagsQuery = useContainerTagsQuery(() => props.repoId, tagSearch);
	const tagOptions = () => (searchedTagsQuery.data?.tags ?? []).map((t) => ({ label: t.tag, value: t.tag }));

	/** The newest tags, or `undefined` until they've been fetched. */
	const latestTags = () =>
		latestTagsQuery.isSuccess && !latestTagsQuery.isPlaceholderData
			? latestTagsQuery.data.tags.map((t) => t.tag)
			: undefined;

	const [pickedTag, setPickedTag] = createSignal<string>();
	let lastPicked: string | undefined;
	let lastLatestTags: string[] = [];
	// The tag the pull command uses. It starts at the newest tag and then only
	// changes when the user picks another, or when the selected tag is deleted
	// (it drops out of the newest tags it was in), so a refresh never swaps it.
	const selectedTag = createMemo<string | undefined>((current) => {
		const picked = pickedTag();
		if (picked !== lastPicked) {
			lastPicked = picked;
			current = picked;
		}
		const tags = latestTags();
		if (tags === undefined) return current;
		if (current === undefined || (lastLatestTags.includes(current) && !tags.includes(current))) {
			current = tags[0];
		}
		lastLatestTags = tags;
		return current;
	});
	/** Whether the repository has been fetched and has no tags to pull. */
	const hasNoTags = () => latestTags()?.length === 0;
	const imagePath = () =>
		`${REGISTRY_DOMAIN ?? "<registry>"}/${workspaceId()}/${get(props.repositoryInfo)?.repository?.name}`;

	return (
		<div class="w-full">
			<Show when={get(props.repositoryInfo)} fallback={<div class="text-gray-400 p-6">Loading...</div>}>
				<div>
					{/* Repository Details */}
					<div>
						<div class="space-y-4">
							<InputWithLabel for="repository-name" label="Repository Name">
								<CopyableField
									variant={CopyableFieldVariant.Input}
									value={imagePath()}
									buttonPosition="start"
								/>
							</InputWithLabel>

							<InputWithLabel for="repository-size" label="Size">
								<Input
									value={formatSize(get(props.repositoryInfo)?.repository?.size)}
									disabled={true}
									name="repository-size"
									placeholder="Repository Size"
									type={InputType.Text}
								/>
							</InputWithLabel>

							<InputWithLabel for="repository-last-updated" label="Last Updated">
								<Tooltip
									content={formatDate(get(props.repositoryInfo)?.repository?.lastUpdated || "")}
									class="text-white"
								>
									<Input
										value={
											get(props.repositoryInfo)?.repository?.lastUpdated
												? formatRelativeTime(
														get(props.repositoryInfo)?.repository?.lastUpdated || ""
													)
												: "N/A"
										}
										disabled={true}
										name="repository-last-updated"
										placeholder="Repository last updated"
										type={InputType.Text}
									/>
								</Tooltip>
							</InputWithLabel>

							<InputWithLabel for="repository-created" label="Created">
								<Tooltip
									content={formatDate(get(props.repositoryInfo)?.repository?.created || "")}
									class="text-white"
								>
									<Input
										value={
											get(props.repositoryInfo)?.repository?.created
												? formatRelativeTime(
														get(props.repositoryInfo)?.repository?.created || ""
													)
												: "N/A"
										}
										disabled={true}
										name="repository-created"
										placeholder="Repository created"
										type={InputType.Text}
									/>
								</Tooltip>
							</InputWithLabel>
						</div>
					</div>

					<div class="py-6">
						<div class="flex items-center justify-between gap-4 mb-2">
							<p class="text-gray-300 text-sm">Pull this image</p>
							<div class="flex items-center gap-2 shrink-0">
								<label for="pull-tag" class="text-gray-300 text-sm">
									Tag
								</label>
								<InputDropdown
									id="pull-tag"
									name="pull-tag"
									class="w-56"
									placeholder="Search tags"
									options={tagOptions}
									value={selectedTag}
									onSelect={setPickedTag}
									onSearch={setTagSearch}
									disabled={hasNoTags}
								/>
							</div>
						</div>
						<Show
							when={latestTags() || latestTagsQuery.isError}
							fallback={
								<div class="flex items-center gap-2 text-grey text-sm">
									<LoadingSpinner size={16} />
									Loading tags…
								</div>
							}
						>
							<Show when={selectedTag()} fallback={<CopyableField value="" innerClass="font-mono" />}>
								{(tag) => <PullCommand reference={`${imagePath()}:${tag()}`} />}
							</Show>
							<Show when={hasNoTags()}>
								<Alert
									type="error"
									class="mt-2"
									message="You haven't pushed anything yet. Follow the steps below to push an image with a tag."
								/>
							</Show>
						</Show>
					</div>

					<CollapsiblePushInstructions
						repositoryName={get(props.repositoryInfo)?.repository?.name}
						defaultOpen={hasNoTags()}
					/>
				</div>
			</Show>
		</div>
	);
};

export default General;

const CollapsiblePushInstructions = (props: {
	repositoryName: string | undefined;
	/** Starts expanded, e.g. when nothing has been pushed yet. A click overrides it. */
	defaultOpen?: boolean;
}) => {
	// `undefined` until the user toggles it, so `defaultOpen` can still apply
	// once the tags have loaded.
	const [toggled, setToggled] = createSignal<boolean>();
	const open = () => toggled() ?? !!props.defaultOpen;

	return (
		<div class="border-t border-border-color pt-4">
			<button
				type="button"
				onClick={() => setToggled(!open())}
				class="flex items-center gap-2 text-sm text-gray-300 hover:text-white"
			>
				<FiChevronRight size={16} class={`transition-transform ${open() ? "rotate-90" : ""}`} />
				How to push a new image
			</button>
			<Show when={open()}>
				<PushInstructions repositoryName={props.repositoryName} />
			</Show>
		</div>
	);
};

const PushInstructions = (props: { repositoryName: string | undefined }) => {
	const [workspaceId] = useLastWorkspaceId();

	const registryHost = REGISTRY_DOMAIN ?? "<registry>";
	const registryUrl = () => `${registryHost}/${workspaceId()}/${props.repositoryName || "<repository-name>"}`;
	return (
		<div class="py-8">
			<h2 class="text-white text-lg font-semibold mb-4">Push Instructions</h2>
			<div class="grid grid-cols-1 lg:grid-cols-2 gap-6">
				{/* Build and Push New Image */}
				<div class="border border-border-color rounded-xs p-5">
					<h3 class="text-white text-base font-medium mb-4">Build and Push a New Image</h3>
					<div class="space-y-4">
						{/* Step 1: Login */}
						<div>
							<p class="text-gray-300 text-sm mb-2">1. Login to Patr Registry</p>
							<CopyableField value={`docker login ${registryHost} -u patr`} innerClass="font-mono" />
							<p class="text-gray-300 text-sm mt-2 flex flex-wrap items-center gap-1">
								Use an&nbsp;
								<Link
									href="/profile/api-tokens"
									external={false}
									class="inline-flex items-center gap-1"
								>
									API token <FiExternalLink size={12} />
								</Link>
								&nbsp;as the password, or a&nbsp;
								<Link
									href="/workspace/service-accounts"
									external={false}
									class="inline-flex items-center gap-1"
								>
									service account <FiExternalLink size={12} />
								</Link>
								&nbsp;token for CI.
							</p>
						</div>

						{/* Step 2: Build */}
						<div>
							<p class="text-gray-300 text-sm mb-2">2. Build your Docker image</p>
							<CopyableField value={`docker build -t ${registryUrl()}:<tag> .`} innerClass="font-mono" />
						</div>

						{/* Step 3: Push */}
						<div>
							<p class="text-gray-300 text-sm mb-2">3. Push the image</p>
							<CopyableField value={`docker push ${registryUrl()}:<tag>`} innerClass="font-mono" />
						</div>
					</div>
				</div>

				{/* Push Existing Image */}
				<div class="border border-border-color rounded-xs p-5">
					<h3 class="text-white text-base font-medium mb-4">Push an Existing Image</h3>
					<div class="space-y-4">
						{/* Step 1: Login */}
						<div>
							<p class="text-gray-300 text-sm mb-2">1. Login to Patr Registry</p>
							<CopyableField value={`docker login ${registryHost} -u patr`} innerClass="font-mono" />
							<p class="text-gray-300 text-sm mt-2 flex flex-wrap items-center gap-1">
								Use an&nbsp;
								<Link
									href="/profile/api-tokens"
									external={false}
									class="inline-flex items-center gap-1"
								>
									API token <FiExternalLink size={12} />
								</Link>
								&nbsp;as the password, or a&nbsp;
								<Link
									href="/workspace/service-accounts"
									external={false}
									class="inline-flex items-center gap-1"
								>
									service account <FiExternalLink size={12} />
								</Link>
								&nbsp;token for CI.
							</p>
						</div>

						{/* Step 2: Tag */}
						<div>
							<p class="text-gray-300 text-sm mb-2">2. Tag the existing image</p>
							<CopyableField
								value={`docker tag <existing-image>:<tag> ${registryUrl()}:<tag>`}
								innerClass="font-mono"
							/>
						</div>

						{/* Step 3: Push */}
						<div>
							<p class="text-gray-300 text-sm mb-2">3. Push the image</p>
							<CopyableField value={`docker push ${registryUrl()}:<tag>`} innerClass="font-mono" />
						</div>
					</div>
				</div>
			</div>
		</div>
	);
};
