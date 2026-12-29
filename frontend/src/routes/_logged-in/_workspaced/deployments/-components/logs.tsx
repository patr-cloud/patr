import { LogTerminal } from "~/components";
import { useLastWorkspaceId } from "~/hooks/state-hooks";

interface DeploymentLogsProps {
	deploymentId: string;
}

const DeploymentLogs = (props: DeploymentLogsProps) => {
	const [workspaceId] = useLastWorkspaceId();
	const deploymentId = () => props.deploymentId;

	return (
		<LogTerminal
			restUrl={`/api/workspace/${workspaceId()}/deployment/${deploymentId()}/logs`}
			wsUrl={`/api/workspace/${workspaceId()}/deployment/${deploymentId()}/logs/stream`}
		/>
	);
};

export default DeploymentLogs;
