import { createFileRoute, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createSignal, Match, onMount, Show, Switch } from "solid-js";
import { Alert, Button, ButtonVariant, Collapse, LoadingState, morphCard } from "~/components";
import { useAuthState } from "~/hooks";
import { useUserInfoQuery } from "~/hooks/fetch";
import { useAcceptInvite } from "~/hooks/use-accept-invite";
import { useLogout } from "~/hooks/use-logout";
import { httpRequest } from "~/utils/http-request";
import { clearPendingInvite, stashPendingInvite } from "~/utils/pending-invite";
import { searchString } from "~/utils/validation";
import { ErrorType } from "~/bindings";
import { PreviewWorkspaceInviteRequest } from "~/bindings/PreviewWorkspaceInviteRequest";
import { PreviewWorkspaceInviteResponse } from "~/bindings/PreviewWorkspaceInviteResponse";

type Status = "loading" | "confirm" | "success" | "loggedOut" | "mismatch" | "expired" | "invalid" | "error";

const statusForError = (error: ErrorType): Status => {
	switch (error) {
		case "inviteEmailMismatch":
			return "mismatch";
		case "inviteExpired":
			return "expired";
		// The second is what a mangled invite ID in the link gets.
		case "inviteNotFound":
		case "wrongParameters":
			return "invalid";
		default:
			return "error";
	}
};

const AcceptInvite = () => {
	const navigate = useNavigate();
	const [authState] = useAuthState();
	const search = Route.useSearch();
	const userInfoQuery = useUserInfoQuery();
	const { acceptInvite, joiningId } = useAcceptInvite();

	const [status, setStatus] = createSignal<Status>("loading");
	const [workspaceName, setWorkspaceName] = createSignal("");
	const [joinFailed, setJoinFailed] = createSignal(false);

	/** Shows another state, with the card resizing to fit it. */
	const changeStatus = (next: Status) => {
		if (next !== status()) morphCard(() => setStatus(next));
	};

	// The login page picks the invite up again once they're in with the right account.
	const { logout: switchAccount, isLoggingOut } = useLogout(() => {
		const { inviteId, email } = search();
		if (inviteId) stashPendingInvite({ inviteId, email });
	});

	// Fetch the workspace name so we can ask the user to confirm before joining.
	// Does not consume the invite.
	const loadPreview = async () => {
		const inviteId = search().inviteId;
		if (!inviteId) return;

		changeStatus("loading");
		const body: PreviewWorkspaceInviteRequest = { inviteId };
		const response = await httpRequest<PreviewWorkspaceInviteResponse>(
			`${import.meta.env.VITE_BASE_URL}/api/user/workspace-invite/preview`,
			{ method: "POST", body: JSON.stringify(body) }
		);

		if (response.ok) {
			setWorkspaceName(response.data.workspaceName);
			changeStatus("confirm");
		} else {
			changeStatus(statusForError(response.data.error));
		}
		// An error can also mean that the session is over, and logging in again
		// should come back here.
		if (status() !== "error") clearPendingInvite();
	};

	const accept = async () => {
		const inviteId = search().inviteId;
		if (!inviteId) return;

		setJoinFailed(false);
		const error = await acceptInvite({ id: inviteId, workspaceName: workspaceName() });
		if (!error) {
			changeStatus("success");
			navigate({ to: "/", replace: true });
			return;
		}

		if (statusForError(error) === "error") {
			setJoinFailed(true);
		} else {
			changeStatus(statusForError(error));
		}
	};

	onMount(() => {
		const { inviteId, email } = search();
		if (!inviteId) {
			setStatus("invalid");
			return;
		}

		// Stash the invite so the user returns to it after authenticating.
		stashPendingInvite({ inviteId, email });

		// Checked here rather than in `beforeLoad`, as the browser doesn't send the
		// auth cookie to the server when the link is opened from an email.
		if (authState()?.type === "LoggedIn") {
			// Show a confirmation screen (with the workspace name) rather than
			// joining immediately.
			void loadPreview();
		} else {
			setStatus("loggedOut");
		}
	});

	return (
		<main class="min-h-screen w-full bg-secondary flex items-center justify-center p-4">
			<Title>Accept Invite | Patr</Title>
			<div
				data-card
				class="bg-secondary p-6 sm:p-12 rounded-sm shadow-2xl w-full max-w-128 border border-secondary-medium text-center wrap-anywhere"
			>
				<Switch>
					<Match when={status() === "loading"}>
						<LoadingState label="Loading your invite…" />
					</Match>
					<Match when={status() === "confirm"}>
						<div>
							<h1 class="text-white text-2xl font-bold mb-4">
								You've been invited to join {workspaceName()}
							</h1>
							<p class="text-grey mb-8">
								Join <span class="text-white">{workspaceName()}</span> to access its resources with the
								roles you've been assigned.
							</p>
							<Collapse when={joinFailed()}>
								<div role="alert" class="pb-3">
									<Alert
										message="Couldn't join the workspace. Please try again."
										type="error"
										class="justify-center"
									/>
								</div>
							</Collapse>
							<div class="flex flex-col gap-3">
								<Button
									variant={ButtonVariant.Contained}
									loading={!!joiningId()}
									loadingContent={() => <span>Joining…</span>}
									onClick={() => void accept()}
								>
									Join {workspaceName()}
								</Button>
								<Button variant={ButtonVariant.Outlined} onClick={() => navigate({ to: "/" })}>
									Maybe later
								</Button>
							</div>
						</div>
					</Match>
					<Match when={status() === "success"}>
						<p class="text-white">You've joined the workspace! Redirecting…</p>
					</Match>
					<Match when={status() === "loggedOut"}>
						<h1 class="text-white text-2xl font-bold mb-4">You've been invited to a workspace</h1>
						<p class="text-grey mb-8">
							To join, log in or create an account with&nbsp;
							<span class="text-white">
								{search().email ?? "the email address the invite was sent to"}
							</span>
							.
						</p>
						<div class="flex flex-col gap-3">
							<Button variant={ButtonVariant.Contained} onClick={() => navigate({ to: "/login" })}>
								Log in
							</Button>
							<Button variant={ButtonVariant.Outlined} onClick={() => navigate({ to: "/sign-up" })}>
								Create an account
							</Button>
						</div>
					</Match>
					<Match when={status() === "mismatch"}>
						<div>
							<h1 class="text-white text-2xl font-bold mb-4">Wrong account</h1>
							<p class="text-grey mb-8">
								This invite is for a different email address.&nbsp;
								<Show when={userInfoQuery.isSuccess && userInfoQuery.data.email}>
									{(email) => (
										<>
											You're signed in as <span class="text-white">{email()}</span>.&nbsp;
										</>
									)}
								</Show>
								Log out, then log in or sign up with the address it was sent to.
							</p>
							<div class="flex flex-col gap-3">
								<Button
									variant={ButtonVariant.Contained}
									loading={isLoggingOut()}
									loadingContent={() => <span>Logging out…</span>}
									onClick={() => void switchAccount()}
								>
									Log out &amp; switch account
								</Button>
								<Button variant={ButtonVariant.Outlined} onClick={() => navigate({ to: "/" })}>
									Go to dashboard
								</Button>
							</div>
						</div>
					</Match>
					<Match when={status() === "expired"}>
						<div>
							<h1 class="text-white text-2xl font-bold mb-4">Invite expired</h1>
							<p class="text-grey mb-8">
								This invite has expired. Ask whoever invited you to send it again.
							</p>
							<Button
								variant={ButtonVariant.Contained}
								class="w-full"
								onClick={() => navigate({ to: "/" })}
							>
								Go to dashboard
							</Button>
						</div>
					</Match>
					<Match when={status() === "invalid"}>
						<div>
							<h1 class="text-white text-2xl font-bold mb-4">Invalid invite</h1>
							<p class="text-grey mb-8">
								This invite no longer exists. It may have been used or withdrawn.
							</p>
							<Button
								variant={ButtonVariant.Contained}
								class="w-full"
								onClick={() => navigate({ to: "/" })}
							>
								Go to dashboard
							</Button>
						</div>
					</Match>
					<Match when={status() === "error"}>
						<div>
							<h1 class="text-white text-2xl font-bold mb-4">Couldn't load your invite</h1>
							<p class="text-grey mb-8">Check your internet connection and try again.</p>
							<div class="flex flex-col gap-3">
								<Button variant={ButtonVariant.Contained} onClick={() => void loadPreview()}>
									Try again
								</Button>
								<Button variant={ButtonVariant.Outlined} onClick={() => navigate({ to: "/" })}>
									Go to dashboard
								</Button>
							</div>
						</div>
					</Match>
				</Switch>
			</div>
		</main>
	);
};

// Links sent before the token was dropped still carry one, which is ignored.
export const Route = createFileRoute("/accept-invite")({
	validateSearch: (search: Record<string, unknown>): { inviteId?: string; email?: string } => ({
		inviteId: searchString(search.inviteId),
		email: searchString(search.email),
	}),
	component: AcceptInvite,
});
