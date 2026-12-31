import { LogTerminal } from "~/components";
import { useLastWorkspaceId } from "~/hooks/state-hooks";

interface RunnerLogsProps {
	runnerId: string;
}

const RunnerLogs = (props: RunnerLogsProps) => {
	const [workspaceId] = useLastWorkspaceId();

	return (
		<LogTerminal
			restUrl={`/api/workspace/${workspaceId()}/runner/${props.runnerId}/logs`}
			wsUrl={`/api/workspace/${workspaceId()}/runner/${props.runnerId}/logs/stream`}
		/>
	);
};

export default RunnerLogs;
