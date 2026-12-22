import { Show } from "solid-js";
import { useNavigate } from "@tanstack/solid-router";
import { Button, ButtonVariant } from "~/components";

interface GithubInviteRequiredProps {
	/** Goes back to try the same GitHub account again, where that's still possible. */
	onRetry?: () => void;
}

/** Shown when a new user signs in with a GitHub account that nobody has invited. */
const GithubInviteRequired = (props: GithubInviteRequiredProps) => {
	const navigate = useNavigate();

	return (
		<div
			data-card
			class="bg-secondary p-6 sm:p-12 rounded-sm shadow-2xl w-full max-w-128 relative z-10 border border-secondary-medium text-center"
		>
			<h1 data-morph="title" class="text-white text-2xl font-bold mb-4">
				You need an invite
			</h1>
			<p class="text-grey mb-8">
				This account's email hasn't been invited. Sign up with the email your invite was sent to, or ask for a
				new invite.
			</p>
			<div class="flex flex-col gap-3">
				<Button variant={ButtonVariant.Contained} onClick={() => navigate({ to: "/sign-up" })}>
					Sign up with a different email
				</Button>
				<Button variant={ButtonVariant.Outlined} onClick={() => navigate({ to: "/login" })}>
					Log in
				</Button>
				<Show when={props.onRetry}>
					<Button onClick={() => props.onRetry?.()} class="text-sm hover:underline">
						I've been invited now, try again
					</Button>
				</Show>
			</div>
		</div>
	);
};

export default GithubInviteRequired;
