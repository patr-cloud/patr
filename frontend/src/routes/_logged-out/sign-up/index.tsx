import { createFileRoute, Link, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createSignal, ErrorBoundary, onMount, Show, Suspense } from "solid-js";
import { CreateAccountRequest, SocialLoginInitiateResponse } from "~/bindings";
import {
	Alert,
	Button,
	Input,
	InputType,
	PasswordInput,
	PasswordStrength,
	useToast,
	Turnstile,
	type TurnstileHandle,
} from "~/components";
import { createAsyncAction } from "~/hooks";
import { useApiEnvironmentQuery } from "~/hooks/fetch";
import { ButtonVariant } from "~/utils/color";
import { IS_CLOUD } from "~/utils/env";
import { httpRequest } from "~/utils/http-request";
import { readPendingInvite } from "~/utils/pending-invite";
import { pendingSignUp, setPendingSignUp, SIGN_UP_CODE_COOLDOWN_MS } from "~/utils/pending-sign-up";
import { validateEmail, validateNameField, validatePassword } from "~/utils/validation";

interface FieldErrors {
	firstName: string;
	lastName: string;
	email: string;
	password: string;
	confirmPassword: string;
}

const emptyErrors: FieldErrors = {
	firstName: "",
	lastName: "",
	email: "",
	password: "",
	confirmPassword: "",
};

const InviteOnlyNotice = () => {
	const apiEnvironmentQuery = useApiEnvironmentQuery({ silent: true });

	return (
		<Show when={apiEnvironmentQuery.data?.signUpMode === "inviteOnly"}>
			<p class="mb-6 p-4 bg-secondary-light border border-border-color rounded-xs text-grey text-sm">
				You need an invite to sign up. Use the email address your invite was sent to. No invite? Ask a workspace
				admin to send you one.
			</p>
		</Show>
	);
};

const SignUp = () => {
	const toast = useToast();
	const navigate = useNavigate();
	const [githubLoading, setGithubLoading] = createSignal(false);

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

	const [firstName, setFirstName] = createSignal("");
	const [lastName, setLastName] = createSignal("");

	const [email, setEmail] = createSignal("");
	const [password, setPassword] = createSignal("");
	const [confirmPassword, setConfirmPassword] = createSignal("");

	const [turnstileToken, setTurnstileToken] = createSignal<string>("");
	let turnstile: TurnstileHandle | undefined;
	const [errors, setErrors] = createSignal<FieldErrors>({ ...emptyErrors });
	/** Whether the email was turned down in a way that logging in could solve. */
	const [suggestLogin, setSuggestLogin] = createSignal(false);
	/** An error with the sign-up as a whole, rather than with one field. */
	const [formError, setFormError] = createSignal("");

	onMount(() => {
		const invitedEmail = readPendingInvite()?.email;
		if (invitedEmail && !email()) setEmail(invitedEmail);
	});

	const [showPasswordStrength, setShowPasswordStrength] = createSignal(false);
	const [passwordAnchor, setPasswordAnchor] = createSignal<HTMLDivElement>();

	const clearError = (field: keyof FieldErrors) => {
		setErrors((prev) => ({ ...prev, [field]: "" }));
	};

	const validateInputs = (): boolean => {
		const newErrors = { ...emptyErrors };
		let valid = true;

		const firstNameError = validateNameField(firstName());
		if (firstNameError) {
			newErrors.firstName = firstNameError;
			valid = false;
		}
		const lastNameError = validateNameField(lastName());
		if (lastNameError) {
			newErrors.lastName = lastNameError;
			valid = false;
		}
		const emailError = validateEmail(email());
		if (emailError) {
			newErrors.email = emailError;
			valid = false;
		}
		if (!password()) {
			newErrors.password = "Password is required.";
			valid = false;
		} else {
			const passwordValidation = validatePassword(password());
			if (!passwordValidation.valid) {
				newErrors.password = passwordValidation.error || "Invalid password.";
				valid = false;
			}
		}
		if (password() !== confirmPassword()) {
			newErrors.confirmPassword = "Passwords do not match.";
			valid = false;
		}

		setErrors(newErrors);
		return valid;
	};

	const { execute: submitSignUp, isLoading } = createAsyncAction(async () => {
		setFormError("");
		setSuggestLogin(false);
		if (!validateInputs()) return;

		if (IS_CLOUD && !turnstileToken()) {
			toast("Please complete the security verification", "error");
			return;
		}

		// No password: it's only sent along with the code, from the next page.
		const requestBody: CreateAccountRequest = {
			email: email().trim(),
			firstName: firstName(),
			lastName: lastName(),
			cfTurnstileToken: IS_CLOUD ? turnstileToken() : "self-hosted",
		};

		const resp = await httpRequest("/api/auth/sign-up", {
			method: "POST",
			body: JSON.stringify(requestBody),
		});
		setTurnstileToken("");
		turnstile?.reset();

		if (resp.ok) {
			const previous = pendingSignUp();
			const isCodeReused =
				previous?.email === requestBody.email && Date.now() - previous.codeSentAt < SIGN_UP_CODE_COOLDOWN_MS;
			setPendingSignUp({
				email: requestBody.email,
				password: password(),
				codeSentAt: isCodeReused ? previous.codeSentAt : Date.now(),
			});
			navigate({ to: "/sign-up/confirm", search: { email: requestBody.email, otp: undefined } });
		} else {
			switch (resp.data.error) {
				case "emailUnavailable":
					setErrors((prev) => ({ ...prev, email: "Email is already in use." }));
					setSuggestLogin(true);
					break;
				case "inviteRequired":
					setErrors((prev) => ({
						...prev,
						email: "There's no active invite for this email. Check that it's the address your invite was sent to, or ask for a new one.",
					}));
					setSuggestLogin(true);
					break;
				default:
					setFormError("Couldn't sign you up. Please try again.");
					break;
			}
		}
	});

	return (
		<>
			<Title>Sign Up | Patr</Title>
			{/* Sign Up Card */}
			<form
				method="post"
				noValidate
				onSubmit={async (e) => {
					e.preventDefault();
					await submitSignUp().catch((e) => {
						setFormError("Couldn't sign you up. Please try again.");
						console.error("Unexpected error during sign-up:", e);
						setTurnstileToken("");
					});
				}}
				class="bg-secondary p-6 sm:p-12 rounded-sm shadow-2xl w-full max-w-128 relative z-10 border border-secondary-medium"
			>
				{/* Header */}
				<div class="mb-10 items-center justify-between flex flex-row">
					<h1 class="font-bold text-2xl text-white">Sign Up</h1>
					<div class="flex flex-row items-baseline">
						<div class="text-gray-400 font-extralight text-sm mr-2">Already a User?</div>
						<Link class="text-primary font-thin text-sm hover:underline" to="/login">
							Login
						</Link>
					</div>
				</div>

				{/* Signing up has to work without knowing the sign-up mode */}
				<ErrorBoundary fallback={null}>
					<Suspense>
						<InviteOnlyNotice />
					</Suspense>
				</ErrorBoundary>

				{/* Form */}
				<div>
					{/* Name Inputs */}
					<div class="flex items-center gap-4 mt-4">
						<div class="flex-1">
							<Input
								type={InputType.Text}
								placeholder="First Name"
								autocomplete="given-name"
								required={true}
								name="first-name"
								id="first-name"
								value={firstName}
								onInput={(e) => {
									setFirstName(e.currentTarget.value);
									clearError("firstName");
								}}
								styleVariant="medium"
							/>
							<Show when={errors().firstName}>
								<div class="mt-1">
									<Alert message={errors().firstName} type="error" />
								</div>
							</Show>
						</div>
						<div class="flex-1">
							<Input
								type={InputType.Text}
								placeholder="Last Name"
								autocomplete="family-name"
								required={true}
								name="last-name"
								id="last-name"
								value={lastName}
								onInput={(e) => {
									setLastName(e.currentTarget.value);
									clearError("lastName");
								}}
								styleVariant="medium"
							/>
							<Show when={errors().lastName}>
								<div class="mt-1">
									<Alert message={errors().lastName} type="error" />
								</div>
							</Show>
						</div>
					</div>

					<Input
						type={InputType.Email}
						placeholder="Email Address"
						autocomplete="username"
						required={true}
						name="email"
						id="email"
						value={email}
						onInput={(e) => {
							setEmail(e.currentTarget.value);
							clearError("email");
						}}
						class="mt-4"
						styleVariant="medium"
					/>
					<Show when={errors().email}>
						<div class="mt-1">
							<Alert message={errors().email} type="error" />
							<Show when={suggestLogin()}>
								<p class="mt-1 text-gray-400 text-sm">
									Already have an account?&nbsp;
									<Link class="text-primary hover:underline" to="/login">
										Log in
									</Link>
								</p>
							</Show>
						</div>
					</Show>

					<div
						ref={setPasswordAnchor}
						class="mt-4"
						onFocusIn={() => setShowPasswordStrength(true)}
						onFocusOut={(e) => {
							if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
								setShowPasswordStrength(false);
							}
						}}
					>
						<PasswordInput
							placeholder="Password"
							autocomplete="new-password"
							required={true}
							name="password"
							id="password"
							value={password}
							onInput={(e) => {
								setPassword(e.currentTarget.value);
								clearError("password");
							}}
							styleVariant="medium"
						/>
					</div>
					<PasswordStrength password={password} anchor={passwordAnchor} show={showPasswordStrength} />
					<Show when={errors().password}>
						<div class="mt-1">
							<Alert message={errors().password} type="error" />
						</div>
					</Show>

					<PasswordInput
						placeholder="Confirm Password"
						autocomplete="new-password"
						required={true}
						name="confirm-password"
						id="confirm-password"
						value={confirmPassword}
						onInput={(e) => {
							setConfirmPassword(e.currentTarget.value);
							clearError("confirmPassword");
						}}
						class="mt-4"
						styleVariant="medium"
					/>
					<Show when={errors().confirmPassword}>
						<div class="mt-1">
							<Alert message={errors().confirmPassword} type="error" />
						</div>
					</Show>

					{/* Turnstile Widget */}
					{IS_CLOUD && (
						<div class="mt-6 flex justify-center">
							<Turnstile
								ref={(handle) => (turnstile = handle)}
								onVerify={setTurnstileToken}
								onExpire={() => setTurnstileToken("")}
								onError={() => setTurnstileToken("")}
								action="sign-up"
							/>
						</div>
					)}

					<Show when={formError()}>
						<div class="mt-6">
							<Alert message={formError()} type="error" />
						</div>
					</Show>

					{/* Sign Up Button */}
					<div class="pt-8 w-full flex flex-row items-center justify-between">
						<Link
							to="/sign-up/confirm"
							search={{ email: undefined, otp: undefined }}
							class="text-primary text-xs hover:underline font-light"
						>
							Have an OTP?
						</Link>
						<Button
							variant={ButtonVariant.Contained}
							class="py-4 text-base font-semibold px-8"
							type="submit"
							loading={isLoading}
							loadingContent={() => <span>Signing up...</span>}
							disabled={IS_CLOUD && !turnstileToken()}
						>
							Sign Up
						</Button>
					</div>

					{/* GitHub SSO */}
					{IS_CLOUD && (
						<>
							<div class="flex items-center gap-3 mb-4">
								<div class="flex-1 h-px bg-secondary-medium" />
								<span class="text-gray-500 text-xs">or</span>
								<div class="flex-1 h-px bg-secondary-medium" />
							</div>
							<Button
								variant={ButtonVariant.Plain}
								class="w-full py-3 mb-2 gap-3 rounded-xs bg-black! text-white! text-sm font-medium border border-white/25 enabled:hover:bg-[#1f1f1f]! enabled:hover:cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed transition-colors duration-200"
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
									class="invert"
								/>
								Continue with GitHub
							</Button>
						</>
					)}
				</div>
			</form>

			{/* Footer */}
			<div class="absolute bottom-6 left-0 right-0 text-center">
				<p class="text-gray-500 text-xs">&copy; {new Date().getFullYear()} Patr. All rights reserved.</p>
			</div>
		</>
	);
};

export const Route = createFileRoute("/_logged-out/sign-up/")({
	component: SignUp,
});
