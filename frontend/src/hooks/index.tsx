import useClickOutside from "~/hooks/click-outside";
import useDismiss from "~/hooks/dismiss";
import { useAuthState, useLastWorkspaceId, useUserInfo } from "~/hooks/state-hooks";
import useIsAllowed from "~/hooks/is-allowed";
import useIsMounted from "~/hooks/is-mounted";
import { useGetPermissions } from "~/hooks/is-allowed";

export {
	useClickOutside,
	useDismiss,
	useAuthState,
	useLastWorkspaceId,
	useUserInfo,
	useIsAllowed,
	useIsMounted,
	useGetPermissions,
};
export { createAsyncAction, createAuthenticatedAction, createFormAction, createLoggedInAction } from "~/hooks/actions";
export type { AuthenticatedActionContext, LoggedInActionContext } from "~/hooks/actions";
export { default as createDraft } from "~/hooks/draft";
export { default as createPaginationState, paginationSearch, recoverFromOutOfBounds } from "~/hooks/pagination";
export type { PaginationSearch, PaginationState } from "~/hooks/pagination";
