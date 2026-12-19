import { createEffect, createSignal, Show } from "solid-js";
import { FiChevronRight, FiExternalLink } from "solid-icons/fi";
import { GetContainerRepositoryInfoResponse } from "~/bindings";
import {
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
import { useContainerTagExistsQuery, useContainerTagsInfiniteQuery } from "~/hooks/fetch";
import { REGISTRY_DOMAIN } from "~/utils/env";
import { MaybeAccessor } from "~/utils/types";
import { PullCommand } from "./registry-ui";

interface GeneralInfoProps {
	repoId: string;
	repositoryInfo: MaybeAccessor<GetContainerRepositoryInfoResponse | undefined>;
}

const General = (props: GeneralInfoProps) => {
	const [workspaceId] = useLastWorkspaceId();

	// The repository's tags, unsearched. The endpoint orders them by when they
	// were last updated, so the first one is the newest.
	const latestTagsQuery = useContainerTagsInfiniteQuery(
		() => props.repoId,
		() => ""
	);
	const [tagSearch, setTagSearch] = createSignal("");
	// What the dropdown lists. When the search is empty this shares the query
	// above, so it's one request.
	const searchedTagsQuery = useContainerTagsInfiniteQuery(() => props.repoId, tagSearch);
	const tagOptions = () =>
		(searchedTagsQuery.data?.pages.flatMap((page) => page.tags) ?? []).map((t) => ({
			label: t.tag,
			value: t.tag,
		}));

	/** Whether this repository's first page of tags has been fetched. */
	const tagsLoaded = () => latestTagsQuery.isSuccess && !latestTagsQuery.isPlaceholderData;
	/** The newest tag, or `undefined` until fetched or when there are none. */
	const newestTag = () => (tagsLoaded() ? latestTagsQuery.data?.pages[0]?.tags[0]?.tag : undefined);
	/** Whether the repository has been fetched and has no tags to pull. */
	const hasNoTags = () => tagsLoaded() && latestTagsQuery.data?.pages[0]?.tags.length === 0;

	// The tag the user picked, and when. A fresh object each time, so picking the
	// same tag again still counts as a new pick.
	const [pick, setPick] = createSignal<{ tag: string; at: number }>();
	// Whether the picked tag still exists, checked by its exact name rather than
	// by whether it's among the tags loaded so far.
	const pickedTagExists = useContainerTagExistsQuery(
		() => props.repoId,
		() => pick()?.tag
	);
	// A picked tag that's been deleted falls back to the newest. Only a check made
	// after the pick counts: an older cached answer may predate the tag being pushed.
	createEffect(() => {
		const current = pick();
		if (
			current &&
			pickedTagExists.isSuccess &&
			pickedTagExists.dataUpdatedAt > current.at &&
			pickedTagExists.data === false
		) {
			setPick(undefined);
		}
	});
	/** The tag the pull command uses: the user's pick, else the newest tag. */
	const selectedTag = () => pick()?.tag ?? newestTag();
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
							{/* Hidden, not removed, while there are no tags, so the layout keeps its space. */}
							<div class={`flex items-center gap-2 shrink-0 ${hasNoTags() ? "invisible" : ""}`}>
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
									onSelect={(tag) => setPick({ tag, at: Date.now() })}
									onSearch={setTagSearch}
									onLoadMore={
										searchedTagsQuery.hasNextPage ? searchedTagsQuery.fetchNextPage : undefined
									}
									isLoadingMore={() => searchedTagsQuery.isFetchingNextPage}
									disabled={hasNoTags}
								/>
							</div>
						</div>
						<Show
							when={tagsLoaded() || latestTagsQuery.isError}
							fallback={
								<div class="flex items-center gap-2 text-grey text-sm">
									<LoadingSpinner size={16} />
									Loading tags…
								</div>
							}
						>
							<Show
								when={selectedTag()}
								fallback={
									// Keeps the command box's space, with the reason it's empty centred in it.
									<div class="relative">
										<CopyableField value="" innerClass="font-mono" class="invisible" />
										<Show when={hasNoTags()}>
											<p class="absolute inset-0 flex items-center justify-center text-center text-sm text-disabled">
												You haven't pushed anything yet. Follow the steps below to push an image
												with a tag.
											</p>
										</Show>
									</div>
								}
							>
								{(tag) => <PullCommand reference={`${imagePath()}:${tag()}`} />}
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
