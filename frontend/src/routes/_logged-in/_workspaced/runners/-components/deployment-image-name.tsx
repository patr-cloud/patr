import { Show } from "solid-js";
import { Deployment, WithId } from "~/bindings";
import { Tooltip } from "~/components";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { useContainerRegistryInfoQuery, useRegistryHost } from "~/hooks/fetch";

const DeploymentImageName = (props: { item: WithId<Deployment> }) => {
	const [workspaceId] = useLastWorkspaceId();
	const registryHost = useRegistryHost();
	const isExternal = () => props.item.registryType === "external";
	const repositoryId = () => (props.item.registryType === "internal" ? props.item.repositoryId : undefined);

	const repoInfoQuery = useContainerRegistryInfoQuery(() => repositoryId() ?? "");

	const fullImage = () => {
		if (props.item.registryType === "external") {
			return `${props.item.registry}/${props.item.imageName}:${props.item.imageTag}`;
		}
		const repoName = repoInfoQuery.isSuccess ? repoInfoQuery.data.repository.name : "...";
		return `${registryHost()}/${workspaceId()}/${repoName}:${props.item.imageTag}`;
	};

	return (
		<Tooltip content={fullImage()} class="min-w-0">
			<span class="truncate font-log text-xs text-grey block">
				<Show
					when={isExternal() || !repoInfoQuery.isPending}
					fallback={<span class="animate-pulse">{fullImage()}</span>}
				>
					<span class="animate-fade-in">{fullImage()}</span>
				</Show>
			</span>
		</Tooltip>
	);
};

export default DeploymentImageName;
