import { createSignal, For, lazy, Suspense } from "solid-js";
import { Title } from "@solidjs/meta";
import Alert from "~/components/alert";
import BgOnboard from "~/components/bg-onboard";
import Button from "~/components/button";
import LoadingState from "~/components/loading-state";
import Collapse from "~/components/motion/collapse";
import { useUserInfoQuery, useUserInvitesQuery } from "~/hooks/fetch";
import { useAcceptInvite } from "~/hooks/use-accept-invite";
import { ButtonVariant } from "~/utils/color";
import { IS_CLOUD } from "~/utils/env";
import { parseDate } from "~/utils/func";

// Lazy + IS_CLOUD-gated so the form tree-shakes out of the self-hosted bundle,
// which has no create-workspace flow.
const CreateFirstWorkspace = IS_CLOUD ? lazy(() => import("~/components/no-workspace/create-first-workspace")) : null;

/** What's between the invites and the form. Part of what opens and closes, so the form slides along. */
const spacing = IS_CLOUD ? "pb-8" : "";

/**
 * Shown in place of the dashboard when a logged-in user has no workspace yet.
 * Lists the invites they can accept, and on cloud lets them create a workspace
 * of their own. There's no redirect: once they're in a workspace, the workspaces
 * query refetches and the workspaced layout swaps this screen out for the
 * dashboard on its own.
 */
const NoWorkspace = () => {
	const userInfoQuery = useUserInfoQuery();
	const invitesQuery = useUserInvitesQuery();
	const { acceptInvite, joiningId } = useAcceptInvite();
	const [joinError, setJoinError] = createSignal("");

	// Reading the data before there is any suspends the page.
	const hasLoaded = () => invitesQuery.dataUpdatedAt > 0;
	const failedToLoad = () => !hasLoaded() && invitesQuery.errorUpdateCount > 0;
	const invites = () => (hasLoaded() ? (invitesQuery.data ?? []) : []);

	const join = async (invite: { id: string; workspaceName: string }) => {
		setJoinError("");
		const { id, workspaceName } = invite;
		const error = await acceptInvite({ id, workspaceName });
		switch (error) {
			case undefined:
				break;
			case "inviteExpired":
				setJoinError(`The invite to ${workspaceName} has expired. Ask whoever invited you to send it again.`);
				break;
			case "inviteNotFound":
				setJoinError(`The invite to ${workspaceName} no longer exists. It may have been used or withdrawn.`);
				break;
			default:
				setJoinError(`Couldn't join ${workspaceName}. Please try again.`);
				break;
		}
	};

	return (
		<div class="min-h-full w-full bg-secondary flex items-center justify-center p-4 relative overflow-hidden">
			<Title>Get Started | Patr</Title>
			<BgOnboard />

			<div class="bg-secondary p-6 sm:p-12 rounded-sm shadow-2xl w-full max-w-128 relative z-10 border border-secondary-medium">
				<Collapse when={!!joinError()}>
					<div role="alert" class="pb-8">
						<Alert message={joinError()} type="error" class="wrap-anywhere" />
					</div>
				</Collapse>
				<Collapse when={failedToLoad()}>
					<div class={spacing}>
						<div class="flex items-center justify-between gap-4">
							<Alert message="Couldn't check if you've been invited to a workspace." type="error" />
							<Button
								variant={ButtonVariant.Outlined}
								class="shrink-0"
								loading={invitesQuery.isFetching}
								loadingContent={() => <span>Trying...</span>}
								onClick={() => void invitesQuery.refetch()}
							>
								Try again
							</Button>
						</div>
					</div>
				</Collapse>
				<Collapse when={!hasLoaded() && !failedToLoad()}>
					<div class={spacing}>
						<LoadingState label="Checking for invites..." size="inline" />
					</div>
				</Collapse>
				<Collapse when={invites().length > 0}>
					<div class={spacing}>
						<h1 class="text-2xl font-bold text-white">You've been invited</h1>
						<p class="text-gray-400 text-sm mb-4">
							Join to get access to someone else's workspace on Patr.
						</p>
						<ul class="flex flex-col gap-2">
							<For each={invites()}>
								{(invite) => (
									<li class="flex items-center gap-4 p-4 bg-secondary-light border border-border-color rounded-xs">
										<div class="flex-1 min-w-0 wrap-anywhere">
											<p class="text-white font-medium">{invite.workspaceName}</p>
											<p class="text-grey text-xs">
												Invited by {invite.inviterName}, expires&nbsp;
												{parseDate(invite.expiry)?.toLocaleDateString("en-US", {
													month: "short",
													day: "numeric",
													year: "numeric",
												})}
											</p>
										</div>
										<Button
											variant={ButtonVariant.Contained}
											class="shrink-0"
											aria-label={`Join ${invite.workspaceName}`}
											loading={joiningId() === invite.id}
											loadingContent={() => <span>Joining...</span>}
											disabled={!!joiningId()}
											onClick={() => void join(invite)}
										>
											Join
										</Button>
									</li>
								)}
							</For>
						</ul>
					</div>
				</Collapse>
				{!IS_CLOUD && (
					<Collapse when={hasLoaded() && invites().length === 0}>
						<div>
							<h1 class="text-2xl font-bold text-white mb-2">You're not in a workspace yet</h1>
							<p class="text-gray-400 text-sm wrap-anywhere">
								Ask a workspace admin to invite&nbsp;
								<span class="text-white">
									{userInfoQuery.isSuccess
										? userInfoQuery.data.email
										: "the email address you signed up with"}
								</span>
								. The invite will show up here.
							</p>
						</div>
					</Collapse>
				)}

				{CreateFirstWorkspace && (
					<Suspense>
						<CreateFirstWorkspace hasInvites={invites().length > 0} />
					</Suspense>
				)}
			</div>
		</div>
	);
};

export default NoWorkspace;
