import { createFileRoute, Link, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createSignal, onCleanup, onMount, untrack } from "solid-js";
import { CompleteSignUpRequest, CompleteSignUpResponse, ResendOtpRequest } from "~/bindings";
import {
	Alert,
	Button,
	ButtonVariant,
	Collapse,
	FieldError,
	Input,
	InputType,
	OtpInput,
	PasswordInput,
	PasswordStrength,
	useToast,
	Turnstile,
	type TurnstileHandle,
} from "~/components";
import { createAsyncAction } from "~/hooks";
import { useFinishLogin } from "~/hooks/use-finish-login";
import { IS_CLOUD } from "~/utils/env";
import { httpRequest } from "~/utils/http-request";
import { pendingSignUp, setPendingSignUp, SIGN_UP_CODE_COOLDOWN_MS } from "~/utils/pending-sign-up";
import { searchString, validatePassword } from "~/utils/validation";
import { setTypedEmail, typedEmail } from "~/routes/_logged-out/-components/typed-email";

const ConfirmSignUp = () => {
	const navigate = useNavigate();
	const finishLogin = useFinishLogin();
	const toast = useToast();

	const search = Route.useSearch();
	const [turnstileToken, setTurnstileToken] = createSignal<string>("");
	let turnstile: TurnstileHandle | undefined;

	// Get the email from URL params or navigation state
	const initialEmail = search().email || "";
	const initialOtp = search().otp || "";

	// Track if the email was pre-filled (from URL or navigation state)
	const emailWasPreFilled = !!initialEmail;

	const [email, setEmail] = createSignal(initialEmail || untrack(typedEmail));
	const [emailError, setEmailError] = createSignal("");
	const [otpDigits, setOtpDigits] = createSignal<string[]>(
		initialOtp
			? [...initialOtp.replace(/\D/g, "").slice(0, 6).padEnd(6, " ")].map((c) => (c === " " ? "" : c))
			: ["", "", "", "", "", ""]
	);

	const [password, setPassword] = createSignal("");
	const [passwordError, setPasswordError] = createSignal("");
	const [showPasswordStrength, setShowPasswordStrength] = createSignal(false);
	const [passwordAnchor, setPasswordAnchor] = createSignal<HTMLDivElement>();

	/** An error with the confirmation as a whole, rather than with one field. */
	const [formError, setFormError] = createSignal("");

	/**
	 * The sign-up this page is confirming, if it was started in this tab. Without
	 * it we don't have the password, so the user has to enter it here.
	 */
	const signUpInThisTab = () => {
		const signUp = pendingSignUp();
		return signUp?.email === email().trim() ? signUp : undefined;
	};

	const [now, setNow] = createSignal(Date.now());
	const [codeSentAt, setCodeSentAt] = createSignal(signUpInThisTab()?.codeSentAt ?? 0);
	const [hasResent, setHasResent] = createSignal(false);
	const secondsUntilResend = () => Math.max(0, Math.ceil((codeSentAt() + SIGN_UP_CODE_COOLDOWN_MS - now()) / 1000));
	const resendCountdown = () =>
		`${Math.floor(secondsUntilResend() / 60)}:${String(secondsUntilResend() % 60).padStart(2, "0")}`;

	onMount(() => {
		const timer = setInterval(() => setNow(Date.now()), 1000);
		onCleanup(() => clearInterval(timer));

		// Clear the code from the URL after reading it. The email stays, so that a
		// reload doesn't lose it.
		if (search().otp) {
			navigate({ to: "/sign-up/confirm", search: { email: search().email, otp: undefined }, replace: true });
		}
	});

	const { execute: submitConfirmation, isLoading } = createAsyncAction(async () => {
		setFormError("");

		if (!email().trim()) {
			setEmailError("Email is required.");
			return;
		}

		const signUp = signUpInThisTab();
		if (!signUp) {
			const passwordValidation = validatePassword(password());
			if (!password() || !passwordValidation.valid) {
				setPasswordError(password() ? passwordValidation.error! : "Password is required.");
				return;
			}
		}

		if (IS_CLOUD && !turnstileToken()) {
			toast("Please complete the security verification", "error");
			return;
		}

		const body: CompleteSignUpRequest = {
			email: email().trim(),
			verificationToken: otpDigits().join(""),
			password: signUp?.password ?? password(),
			cfTurnstileToken: IS_CLOUD ? turnstileToken() : "self-hosted",
		};
		const resp = await httpRequest<CompleteSignUpResponse>("/api/auth/join", {
			method: "POST",
			body: JSON.stringify(body),
		});
		setTurnstileToken("");
		turnstile?.reset();

		if (resp.ok) {
			toast("Your account is ready", "success");
			await finishLogin(resp.data);
			// Only once the page is gone, or the password field would show up on it.
			setPendingSignUp(null);
		} else {
			switch (resp.data.error) {
				case "userNotFound":
					setFormError(
						"That code didn't work. Check it, or resend the code if it's more than 15 minutes old. If you've had 5 wrong tries, wait a day and sign up again."
					);
					break;
				case "inviteRequired":
					setFormError(
						"Your invite has expired or been withdrawn, so this account can't be created. Ask for a new invite."
					);
					break;
				default:
					setFormError("Couldn't confirm your account. Please try again.");
					break;
			}
		}
	});

	const { execute: resendOtp } = createAsyncAction(async () => {
		setFormError("");

		if (!email().trim()) {
			setEmailError("Email is required.");
			return;
		}

		const body: ResendOtpRequest = { email: email().trim() };
		const resp = await httpRequest("/api/auth/resend-otp", {
			method: "POST",
			body: JSON.stringify(body),
		});

		if (!resp.ok) {
			setFormError("Couldn't resend the code. Please try again.");
			return;
		}

		setCodeSentAt(Date.now());
		setNow(Date.now());
		setHasResent(true);
	});

	const handleResendOtp = () => {
		resendOtp().catch(() => {
			setFormError("Couldn't resend the code. Please try again.");
		});
	};

	const onSubmit = async (e: Event) => {
		e.preventDefault();
		await submitConfirmation().catch(() => {
			setFormError("Couldn't confirm your account. Please try again.");
		});
	};

	return (
		<>
			<Title>Confirm Sign Up | Patr</Title>
			<form
				method="post"
				noValidate
				onSubmit={onSubmit}
				data-card
				class="bg-secondary p-6 sm:p-12 rounded-sm shadow-2xl w-full max-w-128 relative z-10 border border-secondary-medium"
			>
				{/* Header */}
				<div class="mb-10 items-center justify-between flex flex-row flex-wrap gap-y-2">
					<h1 data-morph="title" class="font-bold text-2xl text-white">
						Confirm Sign Up
					</h1>
					<div class="flex flex-row items-baseline">
						<div class="text-gray-400 font-extralight text-sm mr-2">Already verified?</div>
						<Link class="text-primary font-thin text-sm hover:underline" to="/login">
							Login
						</Link>
					</div>
				</div>

				{/* Password managers need the email in a real field to know whose password this is */}
				<div data-morph="email">
					<Input
						type={InputType.Text}
						placeholder="Email"
						required={true}
						autocomplete="username"
						name="email"
						id="email"
						value={email}
						readonly={emailWasPreFilled}
						onInput={(e) => {
							setEmail(e.currentTarget.value);
							setTypedEmail(e.currentTarget.value);
							setEmailError("");
							setCodeSentAt(0);
							setHasResent(false);
						}}
						styleVariant="medium"
					/>
					<FieldError message={emailError()} for="email" />
				</div>

				<Collapse when={!signUpInThisTab()}>
					<div class="pt-8">
						<h2 class="text-white text-base font-medium">Enter your password</h2>
						<p class="text-grey text-sm mt-1 mb-3">
							This sign-up started in another tab or device, so we can't be sure it was you. Use the
							password you picked earlier, or choose a new one.
						</p>
						<div
							ref={setPasswordAnchor}
							data-morph="password"
							onFocusIn={() => setShowPasswordStrength(true)}
							onFocusOut={(e) => {
								if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
									setShowPasswordStrength(false);
								}
							}}
						>
							<PasswordInput
								placeholder="Password"
								autocomplete="current-password"
								required={true}
								name="password"
								id="password"
								value={password}
								onInput={(e) => {
									setPassword(e.currentTarget.value);
									setPasswordError("");
								}}
								styleVariant="medium"
							/>
						</div>
						<PasswordStrength password={password} anchor={passwordAnchor} show={showPasswordStrength} />
						<FieldError message={passwordError()} for="password" />
					</div>
				</Collapse>

				{/* OTP Input - 6 digits */}
				<div data-morph="otp" class="mt-8">
					<p class="text-grey text-sm mb-3">Enter the 6-digit code we emailed you.</p>
					<OtpInput inputVariant="medium" otpDigits={otpDigits} setOtpDigits={setOtpDigits} />
				</div>

				{/* Turnstile Widget */}
				{IS_CLOUD && (
					<div class="mt-6 flex justify-center">
						<Turnstile
							ref={(handle) => (turnstile = handle)}
							onVerify={setTurnstileToken}
							onExpire={() => setTurnstileToken("")}
							onError={() => setTurnstileToken("")}
							action="complete-sign-up"
						/>
					</div>
				)}

				<Collapse when={hasResent()}>
					<p class="pt-6 text-grey text-sm">
						If your last code is more than 5 minutes old, a new one is on its way. If not, use the one you
						already have.
					</p>
				</Collapse>

				<Collapse when={!!formError()}>
					<div role="alert" class="pt-6">
						<Alert message={formError()} type="error" />
					</div>
				</Collapse>

				{/* Buttons */}
				<div class="pt-8 w-full flex flex-row items-center justify-between">
					<div class="flex items-center gap-4">
						<Link to="/sign-up" class="text-primary text-xs hover:underline font-light">
							Back to Sign Up
						</Link>
						<button
							type="button"
							class="interactive text-grey text-xs enabled:hover:text-primary enabled:hover:underline disabled:text-disabled disabled:cursor-not-allowed font-light"
							disabled={secondsUntilResend() > 0}
							onClick={handleResendOtp}
						>
							{secondsUntilResend() > 0 ? `Resend Code in ${resendCountdown()}` : "Resend Code"}
						</button>
					</div>
					<div data-morph="submit">
						<Button
							loading={isLoading}
							loadingContent={() => <span>Confirming...</span>}
							variant={ButtonVariant.Contained}
							class="py-4 text-base font-semibold px-8"
							type="submit"
							disabled={(IS_CLOUD && !turnstileToken()) || otpDigits().some((d) => d === "")}
						>
							Confirm
						</Button>
					</div>
				</div>
			</form>

			{/* Footer */}
			<div class="absolute bottom-6 left-0 right-0 text-center">
				<p class="text-gray-500 text-xs">&copy; {new Date().getFullYear()} Patr. All rights reserved.</p>
			</div>
		</>
	);
};

export const Route = createFileRoute("/_logged-out/sign-up/confirm")({
	validateSearch: (search: Record<string, unknown>): { email?: string; otp?: string } => ({
		email: searchString(search.email),
		otp: searchString(search.otp),
	}),
	component: ConfirmSignUp,
});
