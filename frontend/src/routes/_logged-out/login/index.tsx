import { createFileRoute, Link } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import {
	Button,
	Collapse,
	FieldError,
	Input,
	InputType,
	type InputEventT,
	PasswordInput,
	OtpInput,
	useToast,
	Turnstile,
	type TurnstileHandle,
} from "~/components";
import { ButtonVariant } from "~/utils/color";
import { createSignal, ErrorBoundary, onMount, Show, Suspense, untrack } from "solid-js";
import { SocialLoginInitiateResponse, LoginRequest, LoginResponse } from "~/bindings";
import { httpRequest } from "~/utils/http-request";
import { createAsyncAction } from "~/hooks";
import { useApiEnvironmentQuery } from "~/hooks/fetch";
import { useFinishLogin } from "~/hooks/use-finish-login";
import { IS_CLOUD } from "~/utils/env";
import { readPendingInvite } from "~/utils/pending-invite";
import { EMAIL_PATTERN, validateEmail } from "~/utils/validation";
import { setTypedEmail, typedEmail } from "~/routes/_logged-out/-components/typed-email";

interface InputFields {
	email: string;
	password: string;
	mfaOtp: string;
}

const SignUpLink = () => (
	<div class="flex flex-row items-end">
		<div class="text-gray-400 font-extralight text-sm mr-2">New User?</div>
		<Link class="text-primary font-thin text-sm hover:underline" to="/sign-up">
			Sign Up
		</Link>
	</div>
);

/** How to get an account, which depends on who this instance lets sign up. */
const SignUpPrompt = (props: { hasInvite: boolean }) => {
	const apiEnvironmentQuery = useApiEnvironmentQuery({ silent: true });

	return (
		<Show
			when={apiEnvironmentQuery.data?.signUpMode === "inviteOnly" && !props.hasInvite}
			fallback={<SignUpLink />}
		>
			<p class="w-full text-gray-400 font-light text-sm animate-fade-in">
				New here? Sign-up is by invite only. Open the link in your invite email to get started.
			</p>
		</Show>
	);
};

const Login = () => {
	const finishLogin = useFinishLogin();
	const toast = useToast();
	const [githubLoading, setGithubLoading] = createSignal(false);
	const [showMfa, setShowMfa] = createSignal(false);
	const [mfaOtp, setMfaOtp] = createSignal("");
	const [turnstileToken, setTurnstileToken] = createSignal<string>("");
	let turnstile: TurnstileHandle | undefined;
	const [inputs, setInputs] = createSignal<InputFields>({
		email: untrack(typedEmail),
		password: "",
		mfaOtp: "",
	});
	const [inputError, setInputError] = createSignal<InputFields>({
		email: "",
		password: "",
		mfaOtp: "",
	});

	const [hasInvite, setHasInvite] = createSignal(false);
	onMount(() => {
		const invite = readPendingInvite();
		if (!invite) return;
		setHasInvite(true);
		if (!invite.email || typedEmail()) return;
		setTypedEmail(invite.email);
		setInputs((prev) => ({ ...prev, email: typedEmail() }));
	});

	const handleInput = (e: InputEventT) => {
		e.preventDefault();

		const { id, value } = e.currentTarget;

		setInputs((prev) => ({ ...prev, [id]: value }));
		if (id === "email") setTypedEmail(value);
		setInputError((prev) => ({ ...prev, [id]: "" }));
	};

	const validateInputs = (): boolean => {
		const { email, password } = inputs();

		const emailError = validateEmail(email);
		if (emailError) {
			setInputError((prev) => ({ ...prev, email: emailError }));
			return false;
		}

		if (password.length === 0) {
			setInputError((prev) => ({
				...prev,
				password: "Password cannot be empty.",
			}));
			return false;
		}

		if (IS_CLOUD && !turnstileToken()) {
			toast("Please complete the security verification", "error");
			return false;
		}

		return true;
	};

	const handleGithubSignIn = IS_CLOUD
		? async () => {
				setGithubLoading(true);

				try {
					const resp = await httpRequest<SocialLoginInitiateResponse>("/api/auth/social-login/github", {
						method: "POST",
					});
					if (resp.ok) {
						window.location.href = resp.data.authorizeUrl;
						return;
					}

					toast("Could not initiate GitHub sign-in. Please try again.", "error");
				} catch {
					toast("Could not initiate GitHub sign-in. Please try again.", "error");
				} finally {
					setGithubLoading(false);
				}
			}
		: undefined;

	const { execute: submitLogin, isLoading } = createAsyncAction(async () => {
		const { email, password } = inputs();
		if (!validateInputs()) return;

		const requestBody: LoginRequest = {
			email,
			password,
			mfaOtp: showMfa() && mfaOtp() !== "" ? mfaOtp() : undefined,
			cfTurnstileToken: IS_CLOUD ? turnstileToken() : "self-hosted",
		};

		const loginResp = await httpRequest<LoginResponse>("/api/auth/sign-in", {
			method: "POST",
			body: JSON.stringify(requestBody),
		});
		setTurnstileToken("");
		turnstile?.reset();

		if (loginResp.ok) {
			console.log("Login successful");
			await finishLogin(loginResp.data);
		} else {
			console.error("Error during login:", loginResp);
			switch (loginResp.data.error) {
				case "invalidPassword":
					setInputError((prev) => ({
						...prev,
						password: "Incorrect password. Please try again.",
					}));
					break;
				case "userNotFound":
				case "invalidEmail":
					setInputError((prev) => ({
						...prev,
						email: "User not found. Please check your email.",
					}));
					break;
				case "mfaRequired":
					setShowMfa(true);
					break;
				default:
					toast("Error during login: " + loginResp.statusText, "error");
					break;
			}
		}
	});

	return (
		<>
			<Title>Login | Patr</Title>
			{/* Login Card */}
			<form
				method="post"
				noValidate
				onSubmit={async (e) => {
					e.preventDefault();
					await submitLogin().catch(() => {
						toast("An unexpected error occurred. Please try again.", "error");
					});
				}}
				data-card
				class="bg-secondary p-6 sm:p-12 rounded-sm shadow-2xl w-full max-w-128 relative z-10 border border-secondary-medium"
			>
				{/* Header */}
				<div class="mb-10 items-center justify-between flex flex-row flex-wrap gap-y-3">
					<h1 data-morph="title" class="font-bold text-2xl text-white">
						Login
					</h1>
					{/* Logging in has to work without knowing the sign-up mode */}
					<ErrorBoundary fallback={<SignUpLink />}>
						<Suspense fallback={<SignUpLink />}>
							<SignUpPrompt hasInvite={hasInvite()} />
						</Suspense>
					</ErrorBoundary>
				</div>

				{/* Form */}
				<div>
					{/** TODO: add min max values for input */}
					<div data-morph="email">
						<Input
							required={true}
							type={InputType.Text}
							placeholder="Email"
							autocomplete="email"
							pattern={EMAIL_PATTERN}
							title="Enter the email you signed up with."
							id="email"
							name="email"
							class="mt-4"
							styleVariant="medium"
							value={inputs().email}
							onInput={handleInput}
						/>
						<FieldError message={inputError().email} for="email" />
					</div>

					<div data-morph="password">
						<PasswordInput
							required={true}
							placeholder="Password"
							autocomplete="current-password"
							id="password"
							name="password"
							class="mt-4"
							styleVariant="medium"
							value={inputs().password}
							onInput={handleInput}
						/>
						<FieldError message={inputError().password} for="password" />
					</div>

					<Collapse when={showMfa()}>
						<div data-morph="otp">
							<p class="mt-4 text-sm text-grey">Enter the 6-digit code from your authenticator app</p>
							<OtpInput
								outerClass="mt-4"
								inputVariant="medium"
								otpDigits={() => mfaOtp().split("")}
								setOtpDigits={(digits) => setMfaOtp(digits.join(""))}
							/>
						</div>
					</Collapse>

					{/* Turnstile Widget */}
					{IS_CLOUD && (
						<div class="mt-6 flex justify-center">
							<Turnstile
								ref={(handle) => (turnstile = handle)}
								onVerify={setTurnstileToken}
								onExpire={() => setTurnstileToken("")}
								onError={() => setTurnstileToken("")}
								action="login"
							/>
						</div>
					)}

					{/* Login Button */}
					<div class="pt-8 w-full flex flex-row items-center justify-between">
						<Link to="/forgot-password" class="text-primary text-xs hover:underline font-light">
							Forgot password?
						</Link>
						<div data-morph="submit">
							<Button
								variant={ButtonVariant.Contained}
								class="py-4 text-base font-semibold px-8"
								type="submit"
								loading={isLoading}
								loadingContent={() => <span>Logging in...</span>}
								disabled={IS_CLOUD && !turnstileToken()}
							>
								Login
							</Button>
						</div>
					</div>
				</div>

				{/* GitHub SSO */}
				{IS_CLOUD && (
					<div data-morph="github">
						<div class="flex items-center gap-3 my-4">
							<div class="flex-1 h-px bg-secondary-medium" />
							<span class="text-gray-500 text-xs">or</span>
							<div class="flex-1 h-px bg-secondary-medium" />
						</div>
						<Button
							variant={ButtonVariant.Plain}
							class="w-full py-3 mb-2 gap-3 rounded-xs bg-black! text-white! text-sm font-medium border border-white/25 enabled:hover:bg-[#1f1f1f]! enabled:hover:cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed"
							type="button"
							loading={githubLoading}
							loadingContent={() => <span>Redirecting to GitHub...</span>}
							onClick={handleGithubSignIn}
						>
							<img
								src="/icons/github.svg"
								alt=""
								aria-hidden="true"
								height="20"
								width="20"
								class="h-5 invert"
							/>
							Continue with GitHub
						</Button>
					</div>
				)}
			</form>

			{/* Footer */}
			<div class="absolute bottom-6 left-0 right-0 text-center">
				<p class="text-gray-500 text-xs">&copy; {new Date().getFullYear()} Patr. All rights reserved.</p>
			</div>
		</>
	);
};

export const Route = createFileRoute("/_logged-out/login/")({
	component: Login,
});
