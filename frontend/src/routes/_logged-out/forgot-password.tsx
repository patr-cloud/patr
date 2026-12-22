import { createFileRoute, Link } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createSignal, Show } from "solid-js";
import {
	Button,
	FieldError,
	Input,
	InputType,
	useToast,
	Turnstile,
	type TurnstileHandle,
	morphCard,
} from "~/components";
import { ButtonVariant } from "~/utils/color";
import { IS_CLOUD } from "~/utils/env";
import { httpRequest } from "~/utils/http-request";
import { createAsyncAction } from "~/hooks";
import { setTypedEmail, typedEmail } from "./-components/typed-email";

const ForgotPassword = () => {
	const toast = useToast();
	const [emailError, setEmailError] = createSignal("");
	const [submitted, setSubmitted] = createSignal(false);
	const [turnstileToken, setTurnstileToken] = createSignal<string>("");
	let turnstile: TurnstileHandle | undefined;

	const { execute: handleSubmit, isLoading } = createAsyncAction(async () => {
		if (!typedEmail().trim()) {
			setEmailError("Email is required.");
			return;
		}

		if (IS_CLOUD && !turnstileToken()) {
			toast("Please complete the security verification", "error");
			return;
		}

		const resp = await httpRequest("/api/auth/forgot-password", {
			method: "POST",
			body: JSON.stringify({
				email: typedEmail(),
				cfTurnstileToken: IS_CLOUD ? turnstileToken() : "self-hosted",
			}),
		});
		setTurnstileToken("");
		turnstile?.reset();

		if (resp.ok) {
			morphCard(() => setSubmitted(true));
		} else {
			toast("Failed to send reset link. Please try again.", "error");
		}
	});

	return (
		<>
			<Title>Reset Password | Patr</Title>
			<form
				noValidate
				data-card
				class="bg-secondary p-6 sm:p-12 rounded-sm shadow-2xl w-full max-w-128 relative z-10 border border-secondary-medium"
				onSubmit={async (e) => {
					e.preventDefault();
					await handleSubmit().catch(() => {
						toast("An unexpected error occurred. Please try again.", "error");
					});
				}}
			>
				{/* Header */}
				<div class="mb-10 items-center justify-between flex flex-row flex-wrap gap-y-2">
					<h1 data-morph="title" class="font-bold text-2xl text-white">
						Reset Password
					</h1>
					<div class="flex flex-row items-baseline">
						<div class="text-gray-400 font-extralight text-sm mr-2">Remember it?</div>
						<Link class="text-primary font-thin text-sm hover:underline" to="/login">
							Login
						</Link>
					</div>
				</div>

				<Show
					when={!submitted()}
					fallback={
						/* Success Message */
						<div class="text-center">
							<div class="mb-6">
								<div class="w-16 h-16 bg-success/20 rounded-full flex items-center justify-center mx-auto mb-4">
									<svg
										class="w-8 h-8 text-success"
										fill="none"
										stroke="currentColor"
										viewBox="0 0 24 24"
									>
										<path
											stroke-linecap="round"
											stroke-linejoin="round"
											stroke-width="2"
											d="M3 8l7.89 5.26a2 2 0 002.22 0L21 8M5 19h14a2 2 0 002-2V7a2 2 0 00-2-2H5a2 2 0 00-2 2v10a2 2 0 002 2z"
										/>
									</svg>
								</div>
								<h2 class="text-xl font-semibold text-white mb-2">Check Your Email</h2>
								<p class="text-grey text-sm">
									We've sent password reset instructions to the recovery email for&nbsp;
									<span class="text-white font-medium">{typedEmail()}</span>
								</p>
							</div>
							<div class="mt-8 pt-6 border-t border-border-color">
								<p class="text-grey text-sm mb-4">
									Didn't receive the email? Check your spam folder or
								</p>
								<button
									type="button"
									onClick={() => morphCard(() => setSubmitted(false))}
									class="interactive text-primary font-medium hover:underline text-sm"
								>
									Try again
								</button>
							</div>
						</div>
					}
				>
					{/* Form */}
					<div>
						<div data-morph="email">
							<Input
								type={InputType.Text}
								placeholder="Email"
								autocomplete="email"
								required={true}
								name="email"
								id="email"
								value={typedEmail}
								onInput={(e: Event) => {
									setTypedEmail((e.currentTarget as HTMLInputElement).value);
									setEmailError("");
								}}
								styleVariant="medium"
							/>
							<FieldError message={emailError()} for="email" />
						</div>

						{/* Turnstile Widget */}
						{IS_CLOUD && (
							<div class="mt-6 flex justify-center">
								<Turnstile
									ref={(handle) => (turnstile = handle)}
									onVerify={setTurnstileToken}
									onExpire={() => setTurnstileToken("")}
									onError={() => setTurnstileToken("")}
									action="forgot-password"
								/>
							</div>
						)}

						{/* Submit Button */}
						<div class="pt-8 w-full flex flex-row items-center justify-end">
							<div data-morph="submit">
								<Button
									variant={ButtonVariant.Contained}
									class="py-4 text-base font-semibold px-8"
									type="submit"
									loading={isLoading}
									loadingContent={() => <span>Sending...</span>}
									disabled={IS_CLOUD && !turnstileToken()}
								>
									Send Reset Link
								</Button>
							</div>
						</div>
					</div>
				</Show>
			</form>

			{/* Footer */}
			<div class="absolute bottom-6 left-0 right-0 text-center">
				<p class="text-gray-500 text-xs">&copy; {new Date().getFullYear()} Patr. All rights reserved.</p>
			</div>
		</>
	);
};

export const Route = createFileRoute("/_logged-out/forgot-password")({
	component: ForgotPassword,
});
