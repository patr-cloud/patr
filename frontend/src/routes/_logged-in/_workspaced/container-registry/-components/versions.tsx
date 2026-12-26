import { linkOptions, useNavigate } from "@tanstack/solid-router";
import { createSignal, For, Show } from "solid-js";
import { FiChevronRight, FiTrash2 } from "solid-icons/fi";
import {
	ClickableRow,
	Collapse,
	CopyableField,
	CopyableFieldVariant,
	ExpandableRow,
	IconButton,
	Link,
	ListSkeleton,
	LoadingState,
	Table,
	useToast,
} from "~/components";
import { Color } from "~/utils/color";
import { formatRelativeTime, formatSize, get } from "~/utils/func";
import { httpRequest } from "~/utils/http-request";
import { useIsAllowed } from "~/hooks";
import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";
import { useContainerManifestDetailsQuery } from "~/hooks/fetch";
import { ContainerRepositoryManifestInfo, ListContainerRepositoryManifestsResponse } from "~/bindings";
import { MaybeAccessor } from "~/utils/types";
import { formatPlatform, KindBadge, PlatformSummary, shortDigest } from "./registry-ui";

const HEADINGS = ["Tags", "Platform", "Size", "Created", ""];
const COLUMN_GRIDS = ["flex-3", "flex-3", "flex-2", "flex-2", "flex-2"];

/** What shows until the images have loaded. */
export const VersionsSkeleton = () => (
	<ListSkeleton
		label="Loading images..."
		column_grids={COLUMN_GRIDS}
		headings={HEADINGS}
		cells={["text", "text", "text", "text", "icon"]}
	/>
);

interface VersionsProps {
	repoId: string;
	/** The base image path, e.g. `registry.patr.cloud/<workspace>/<repo>`. */
	imagePath: string;
	manifests: MaybeAccessor<ListContainerRepositoryManifestsResponse>;
	refetch?: () => void | Promise<void>;
}

/**
 * The "Images" tab: a tag-centric list of everything pushed to a repository.
 * Single-platform images and artifacts are plain rows that open a detail page;
 * a multi-arch index expands in place to its per-platform children. Manifests
 * with no tag pointing at them are tucked into a collapsed "Untagged" section.
 */
const Versions = (props: VersionsProps) => {
	const all = () => get(props.manifests).manifests ?? [];
	const tagged = () => all().filter((manifest) => manifest.tags.length > 0);
	const untagged = () => all().filter((manifest) => manifest.tags.length === 0);
	const [showUntagged, setShowUntagged] = createSignal(false);
	const canDelete = useIsAllowed("containerRegistryRepository", "deleteManifest", () => props.repoId);

	return (
		<div class="w-full flex flex-col gap-6">
			<Show
				when={all().length > 0}
				fallback={
					<div class="w-full text-center py-16 animate-rise-in">
						<p class="text-white text-lg">No images yet</p>
						<p class="text-gray-400 text-sm mt-2">
							<Link href={`/container-registry/${props.repoId}?tab=`} external={false} class="inline">
								Push an image
							</Link>{" "}
							to this repository to get started.
						</p>
					</div>
				}
			>
				<Table
					column_grids={COLUMN_GRIDS}
					headings={HEADINGS}
					rows={tagged()}
					renderRow={(manifest) => (
						<VersionRow
							manifest={manifest}
							repoId={props.repoId}
							imagePath={props.imagePath}
							canDelete={canDelete()}
							refetch={props.refetch}
						/>
					)}
				/>

				<Show when={untagged().length > 0}>
					<div class="flex flex-col gap-2">
						<button
							type="button"
							onClick={() => setShowUntagged((value) => !value)}
							class="interactive flex items-center gap-2 text-sm text-gray-300 cursor-pointer hover:text-white w-fit"
						>
							<FiChevronRight
								size={16}
								class={`transition-[rotate] ease-out-quint motion-reduce:transition-none ${showUntagged() ? "rotate-90" : ""}`}
							/>
							Untagged ({untagged().length})
						</button>
						<div>
							<p class="text-xs text-gray-500 pl-6">
								Images with no version label pointing at them — usually older builds a tag has since
								moved away from.
							</p>
							<Collapse when={showUntagged()}>
								<div class="pt-2">
									<Table
										column_grids={COLUMN_GRIDS}
										headings={HEADINGS}
										rows={untagged()}
										renderRow={(manifest) => (
											<VersionRow
												manifest={manifest}
												repoId={props.repoId}
												imagePath={props.imagePath}
												canDelete={canDelete()}
												refetch={props.refetch}
											/>
										)}
									/>
								</div>
							</Collapse>
						</div>
					</div>
				</Show>
			</Show>
		</div>
	);
};

export default Versions;

/** A single top-level row: an expandable index, or a plain image/artifact row. */
const VersionRow = (props: {
	manifest: ContainerRepositoryManifestInfo;
	repoId: string;
	imagePath: string;
	canDelete: boolean;
	refetch?: () => void | Promise<void>;
}) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const toast = useToast();
	const [isDeleting, setIsDeleting] = createSignal(false);

	// Prefer a tag in the URL when the image has one; fall back to the digest for
	// untagged manifests.
	const detailLink = () =>
		linkOptions({
			to: "/container-registry/$id/manifest/$digest",
			params: { id: props.repoId, digest: props.manifest.tags[0] ?? props.manifest.digest },
		});

	const handleDelete = async () => {
		const auth = authState();
		const wsId = workspaceId();
		if (!auth || auth.type !== "LoggedIn" || !wsId) {
			toast("User not logged in", "error");
			return;
		}
		setIsDeleting(true);
		const response = await httpRequest(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/container-registry/${props.repoId}/manifest/${props.manifest.digest}`,
			{ method: "DELETE" }
		);
		if (!response.ok) {
			toast("Failed to delete image", "error");
			setIsDeleting(false);
			return;
		}
		toast("Image deleted successfully", "success");
		await props.refetch?.();
		setIsDeleting(false);
	};

	return (
		<Show
			when={props.manifest.kind === "index"}
			fallback={
				<ClickableRow link={detailLink()} inert={isDeleting()}>
					<RowCells manifest={props.manifest} canDelete={props.canDelete} onDelete={handleDelete} />
				</ClickableRow>
			}
		>
			<ExpandableRow
				inert={isDeleting}
				summary={(open) => (
					<RowCells
						manifest={props.manifest}
						open={open()}
						showChevron
						canDelete={props.canDelete}
						onDelete={handleDelete}
					/>
				)}
			>
				<IndexPanel repoId={props.repoId} manifest={props.manifest} />
			</ExpandableRow>
		</Show>
	);
};

/** The cells shared by every version row, with an optional leading chevron. */
const RowCells = (props: {
	manifest: ContainerRepositoryManifestInfo;
	showChevron?: boolean;
	open?: boolean;
	canDelete: boolean;
	onDelete: () => void;
}) => {
	return (
		<>
			<td role="cell" class="flex-3 min-w-0">
				<div class="flex items-center gap-2 w-full min-w-0">
					<span class="w-4 shrink-0 flex items-center justify-center">
						<Show when={props.showChevron}>
							<FiChevronRight
								size={16}
								class={`text-gray-400 transition-[rotate] ease-out-quint motion-reduce:transition-none ${
									props.open ? "rotate-90" : ""
								}`}
							/>
						</Show>
					</span>
					<Show
						when={props.manifest.tags.length > 0}
						fallback={
							<span class="flex items-center gap-1 min-w-0 text-gray-500">
								<span class="italic shrink-0">Untagged ·</span>
								<CopyableField
									variant={CopyableFieldVariant.Text}
									value={props.manifest.digest}
									innerClass="truncate max-w-40"
								/>
							</span>
						}
					>
						<span class="flex flex-wrap gap-1 min-w-0">
							<For each={props.manifest.tags}>
								{(tag) => (
									<CopyableField variant={CopyableFieldVariant.Text} value={tag} class="chip-tag" />
								)}
							</For>
						</span>
					</Show>
				</div>
			</td>
			<td role="cell" class="flex-3 min-w-0 flex items-center gap-2">
				<PlatformSummary kind={props.manifest.kind} platforms={props.manifest.platforms} />
				<KindBadge kind={props.manifest.kind} />
			</td>
			<td role="cell" class="flex-2 text-gray-400 text-sm">
				{formatSize(props.manifest.size)}
			</td>
			<td role="cell" class="flex-2 text-gray-400 text-sm">
				{formatRelativeTime(props.manifest.created)}
			</td>
			<td role="cell" class="flex-2 flex items-center justify-center">
				<Show when={props.canDelete}>
					<DeleteButton onDelete={props.onDelete} />
				</Show>
			</td>
		</>
	);
};

/** The inline two-step delete confirmation used on each version row. */
const DeleteButton = (props: { onDelete: () => void }) => {
	// Undefined until it's first asked, so the icon only fades in when it comes back.
	const [confirming, setConfirming] = createSignal<boolean>();

	return (
		<Show
			when={confirming()}
			fallback={
				<IconButton
					label="Delete image"
					color={Color.Error}
					onClick={() => setConfirming(true)}
					class={confirming() === false ? "animate-fade-in" : ""}
				>
					<FiTrash2 size={16} />
				</IconButton>
			}
		>
			<div class="flex flex-row items-center gap-2 animate-fade-in">
				<button
					type="button"
					onClick={() => {
						props.onDelete();
						setConfirming(false);
					}}
					class="interactive text-error cursor-pointer hover:opacity-75 text-xs font-bold"
					title="Confirm delete"
				>
					CONFIRM
				</button>
				<button
					type="button"
					onClick={() => setConfirming(false)}
					class="interactive text-gray-400 cursor-pointer hover:text-white text-xs"
					title="Cancel delete"
				>
					Cancel
				</button>
			</div>
		</Show>
	);
};

/** The panel revealed under a multi-arch index: its per-platform children. */
const IndexPanel = (props: { repoId: string; manifest: ContainerRepositoryManifestInfo }) => {
	const navigate = useNavigate();
	const detailsQuery = useContainerManifestDetailsQuery(
		() => props.repoId,
		() => props.manifest.digest
	);

	return (
		<div class="flex flex-col gap-3">
			<p class="text-sm text-gray-400">
				This version is multi-arch — it bundles one image per platform. Pick a platform to see its details.
			</p>
			<Show when={detailsQuery.isSuccess} fallback={<LoadingState size="inline" label="Loading platforms…" />}>
				<div class="flex flex-col gap-2">
					<For each={detailsQuery.data?.referencedManifests ?? []}>
						{(child) => (
							<button
								type="button"
								onClick={() =>
									navigate({
										to: "/container-registry/$id/manifest/$digest",
										params: { id: props.repoId, digest: child.digest },
									})
								}
								class="interactive-flat flex items-center justify-between gap-4 rounded-xs bg-secondary-light cursor-pointer hover:bg-secondary-medium px-md py-2 text-left"
							>
								<span class="font-mono text-gray-300 w-36 shrink-0">
									{child.platforms[0] ? formatPlatform(child.platforms[0]) : "unknown"}
								</span>
								<span class="font-mono text-gray-500 truncate flex-1 min-w-0">
									{shortDigest(child.digest)}
								</span>
								<span class="text-gray-400 shrink-0">{formatSize(child.size)}</span>
							</button>
						)}
					</For>
				</div>
			</Show>
		</div>
	);
};
