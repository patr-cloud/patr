import { createFileRoute, Link, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createSignal, onMount, untrack } from "solid-js";
import { ResetPasswordRequest } from "~/bindings";
import {
	Button,
	ButtonVariant,
	FieldError,
	Input,
	InputType,
	OtpInput,
	PasswordInput,
	PasswordStrength,
	Turnstile,
	type TurnstileHandle,
	useToast,
} from "~/components";
import { createAsyncAction } from "~/hooks";
import { IS_CLOUD } from "~/utils/env";
import { httpRequest } from "~/utils/http-request";
import { searchString, validatePassword } from "~/utils/validation";
import { setTypedEmail, typedEmail } from "./-components/typed-email";

const ResetPassword = () => {
	const navigate = useNavigate();
	const toast = useToast();

	const search = Route.useSearch();
	const initialEmail = search().email || "";
	const initialOtp = search().otp || "";

	const [email, setEmail] = createSignal(initialEmail || untrack(typedEmail));
	const [emailError, setEmailError] = createSignal("");
	const [otpDigits, setOtpDigits] = createSignal<string[]>(
		initialOtp
			? [...initialOtp.replace(/\D/g, "").slice(0, 6).padEnd(6, " ")].map((c) => (c === " " ? "" : c))
			: ["", "", "", "", "", ""]
	);
	const [newPassword, setNewPassword] = createSignal("");
	const [newPasswordError, setNewPasswordError] = createSignal("");
	const [confirmPassword, setConfirmPassword] = createSignal("");
	const [confirmPasswordError, setConfirmPasswordError] = createSignal("");
	const [turnstileToken, setTurnstileToken] = createSignal<string>("");
	let turnstile: TurnstileHandle | undefined;

	const [showPasswordStrength, setShowPasswordStrength] = createSignal(false);
	const [passwordAnchor, setPasswordAnchor] = createSignal<HTMLDivElement>();

	// Strip query params after reading them so the OTP doesn't linger in the URL.
	onMount(() => {
		if (search().email || search().otp) {
			navigate({
				to: "/reset-password",
				search: { email: undefined, otp: undefined },
				replace: true,
			});
		}
	});

	const { execute: handleSubmit, isLoading } = createAsyncAction(async () => {
		// Re-validate at submit time so users get inline feedback for fields the
		// disabled-button gate doesn't cover (email, password rules, mismatch).
		if (!email().trim()) {
			setEmailError("Email is required.");
			return;
		}

		const pwd = newPassword();
		const pwdCheck = validatePassword(pwd);
		if (!pwdCheck.valid) {
			setNewPasswordError(pwdCheck.error ?? "Password is invalid");
			return;
		}

		if (pwd !== confirmPassword()) {
			setConfirmPasswordError("Passwords do not match.");
			return;
		}

		if (IS_CLOUD && !turnstileToken()) {
			toast("Please complete the security verification", "error");
			return;
		}

		const body: ResetPasswordRequest = {
			email: email().trim(),
			password: pwd,
			verificationToken: otpDigits().join(""),
			cfTurnstileToken: IS_CLOUD ? turnstileToken() : "self-hosted",
		};

		const resp = await httpRequest("/api/auth/reset-password", {
			method: "POST",
			body: JSON.stringify(body),
		});
		setTurnstileToken("");
		turnstile?.reset();

		if (resp.ok) {
			toast("Password reset. You can now log in.", "success");
			navigate({ to: "/login" });
		} else {
			// Mirror the generic-error stance the backend takes — don't leak
			// whether the email existed or the OTP was wrong.
			toast("Invalid or expired reset link. Please request a new one.", "error");
		}
	});

	const onSubmit = async (e: Event) => {
		e.preventDefault();
		await handleSubmit().catch(() => {
			toast("An unexpected error occurred. Please try again.", "error");
		});
	};

	return (
		<>
			<Title>Reset Password | Patr</Title>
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
						Reset Password
					</h1>
					<div class="flex flex-row items-baseline">
						<div class="text-gray-400 font-extralight text-sm mr-2">Remembered it?</div>
						<Link class="text-primary font-thin text-sm hover:underline" to="/login">
							Login
						</Link>
					</div>
				</div>

				<div data-morph="email">
					<Input
						type={InputType.Text}
						placeholder="Email"
						autocomplete="email"
						required={true}
						name="email"
						id="email"
						value={email}
						onInput={(e: Event) => {
							setEmail((e.currentTarget as HTMLInputElement).value);
							setTypedEmail((e.currentTarget as HTMLInputElement).value);
							setEmailError("");
						}}
						styleVariant="medium"
					/>
					<FieldError message={emailError()} for="email" />
				</div>

				<div data-morph="otp" class="mt-6">
					<p class="text-grey text-sm mb-3">Enter the 6-digit verification code sent to your email</p>
					<OtpInput inputVariant="medium" otpDigits={otpDigits} setOtpDigits={setOtpDigits} />
				</div>

				<div
					ref={setPasswordAnchor}
					data-morph="password"
					class="mt-6"
					onFocusIn={() => setShowPasswordStrength(true)}
					onFocusOut={(e) => {
						if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
							setShowPasswordStrength(false);
						}
					}}
				>
					<PasswordInput
						placeholder="New password"
						autocomplete="new-password"
						required={true}
						name="new-password"
						id="new-password"
						value={newPassword}
						onInput={(e) => {
							setNewPassword((e.currentTarget as HTMLInputElement).value);
							setNewPasswordError("");
						}}
						styleVariant="medium"
					/>
				</div>
				<PasswordStrength password={newPassword} anchor={passwordAnchor} show={showPasswordStrength} />
				<FieldError message={newPasswordError()} for="new-password" />

				<div data-morph="confirm-password">
					<PasswordInput
						placeholder="Confirm new password"
						autocomplete="new-password"
						required={true}
						name="confirm-password"
						id="confirm-password"
						value={confirmPassword}
						onInput={(e) => {
							setConfirmPassword((e.currentTarget as HTMLInputElement).value);
							setConfirmPasswordError("");
						}}
						class="mt-4"
						styleVariant="medium"
					/>
					<FieldError message={confirmPasswordError()} for="confirm-password" />
				</div>

				{/* Turnstile Widget */}
				{IS_CLOUD && (
					<div class="mt-6 flex justify-center">
						<Turnstile
							ref={(handle) => (turnstile = handle)}
							onVerify={setTurnstileToken}
							onExpire={() => setTurnstileToken("")}
							onError={() => setTurnstileToken("")}
							action="reset-password"
						/>
					</div>
				)}

				{/* Submit */}
				<div class="pt-8 w-full flex flex-row items-center justify-between">
					<Link to="/forgot-password" class="text-primary text-xs hover:underline font-light">
						Request a new code
					</Link>
					<div data-morph="submit">
						<Button
							loading={isLoading}
							loadingContent={() => <span>Resetting...</span>}
							variant={ButtonVariant.Contained}
							class="py-4 text-base font-semibold px-8"
							type="submit"
							disabled={(IS_CLOUD && !turnstileToken()) || otpDigits().some((d) => d === "")}
						>
							Reset Password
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

export const Route = createFileRoute("/_logged-out/reset-password")({
	validateSearch: (search: Record<string, unknown>): { email?: string; otp?: string } => ({
		email: searchString(search.email),
		otp: searchString(search.otp),
	}),
	component: ResetPassword,
});
