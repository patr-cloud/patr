import { createSignal, JSX } from "solid-js";
import { useToast } from "~/components/toast";
import { useAuthState, useLastWorkspaceId } from "~/hooks/state-hooks";

/**
 * How long a button shows its tick once the action has worked. The action itself
 * has finished by then: its result is returned right away, and nothing waits.
 */
const DONE_MS = 900;

function createAsyncAction<TArgs extends unknown[], TReturn>(fn: (...args: TArgs) => Promise<TReturn>) {
	const [isLoading, setIsLoading] = createSignal(false);
	/** True for a moment after the action resolves to `true`, for `Button`'s tick. */
	const [isDone, setIsDone] = createSignal(false);
	const [error, setError] = createSignal<unknown>(null);

	const execute = async (...args: TArgs): Promise<TReturn> => {
		setIsLoading(true);
		setError(null);
		try {
			const result = await fn(...args);
			if (result === true) {
				setIsDone(true);
				setTimeout(() => setIsDone(false), DONE_MS);
			}
			return result;
		} catch (e) {
			setError(e);
			throw e;
		} finally {
			setIsLoading(false);
		}
	};

	return { execute, isLoading, isDone, error };
}

/** What an action's handler may return: `true` says it worked, which gives its button a tick. */
type ActionResult = boolean | void;

interface AuthenticatedActionContext {
	accessToken: string;
	workspaceId: string;
}

interface LoggedInActionContext {
	accessToken: string;
}

const createLoggedInAction = (handler: (ctx: LoggedInActionContext) => Promise<ActionResult>) => {
	const [authState] = useAuthState();
	const toast = useToast();

	const { execute, isLoading, isDone, error } = createAsyncAction(async () => {
		const auth = authState();
		if (!auth || auth.type !== "LoggedIn") {
			toast("You must be logged in", "error");
			throw new Error("User is not logged in");
		}
		return await handler({ accessToken: auth.accessToken });
	});

	return { execute, isLoading, isDone, error };
};

const createAuthenticatedAction = (handler: (ctx: AuthenticatedActionContext) => Promise<ActionResult>) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const toast = useToast();

	const { execute, isLoading, isDone, error } = createAsyncAction(async () => {
		const auth = authState();
		const currentWorkspaceId = workspaceId();
		if (!auth || auth.type !== "LoggedIn" || !currentWorkspaceId) {
			toast("You must be logged in with a workspace selected", "error");
			throw new Error("User is not logged in or no workspace selected");
		}
		return await handler({ accessToken: auth.accessToken, workspaceId: currentWorkspaceId });
	});

	return { execute, isLoading, isDone, error };
};

const createFormAction = (
	handler: (ctx: AuthenticatedActionContext) => Promise<ActionResult>,
	validate?: () => boolean
) => {
	const { execute, isLoading, isDone, error } = createAuthenticatedAction(handler);

	const onSubmit: JSX.EventHandler<HTMLFormElement, SubmitEvent> = async (e) => {
		e.preventDefault();
		if (validate && !validate()) return;
		await execute().catch(() => {});
	};

	return { onSubmit, isLoading, isDone, error };
};

export { createAsyncAction, createAuthenticatedAction, createFormAction, createLoggedInAction };
export type { AuthenticatedActionContext, LoggedInActionContext };
