import { createSignal } from "solid-js";
import {
	Alert,
	Button,
	ButtonVariant,
	Collapse,
	FieldError,
	InputWithLabel,
	OtpInput,
	PasswordInput,
	PasswordStrength,
	useToast,
} from "~/components";
import { EventT } from "~/utils/types";
import { ChangePasswordRequest, ChangePasswordResponse } from "~/bindings";
import { createAsyncAction, useAuthState } from "~/hooks";
import { httpRequest } from "~/utils/http-request";
import { validatePassword } from "~/utils/validation";

const ChangePasswordSection = () => {
	const [authState] = useAuthState();
	const toast = useToast();

	const [oldPassword, setOldPassword] = createSignal("");
	const [newPassword, setNewPassword] = createSignal("");
	const [confirmPassword, setConfirmPassword] = createSignal("");

	const [showMfa, setShowMfa] = createSignal(false);
	const [mfaOtp, setMfaOtp] = createSignal("");

	const [showPasswordStrength, setShowPasswordStrength] = createSignal(false);
	const [passwordAnchor, setPasswordAnchor] = createSignal<HTMLDivElement>();

	const [inputError, setInputError] = createSignal({
		oldPassword: "",
		newPassword: "",
		confirmPassword: "",
		mfaOtp: "",
		error: "",
	});

	const {
		execute: updatePassword,
		isLoading: isUpdating,
		isDone: isUpdated,
	} = createAsyncAction(async () => {
		try {
			const body: ChangePasswordRequest = {
				currentPassword: oldPassword(),
				newPassword: newPassword(),
			};

			if (showMfa()) {
				body.mfaOtp = mfaOtp();
			}

			const response = await httpRequest<ChangePasswordResponse>(
				`${import.meta.env.VITE_BASE_URL}/api/user/change-password`,
				{
					method: "POST",
					body: JSON.stringify(body),
				}
			);

			if (!response.ok) {
				console.error("Failed to change password:", response.data.error);
				switch (response.data.error) {
					case "mfaRequired":
						setShowMfa(true);
						break;
					case "invalidPassword":
						toast("Current password is incorrect", "error");
						break;
					default:
						toast("Failed to change password", "error");
						setInputError((prev) => ({
							...prev,
							error: response.data.message,
						}));
				}
				return false;
			}

			toast("Password updated successfully", "success");
			// Clear input fields
			setOldPassword("");
			setNewPassword("");
			setConfirmPassword("");
			setMfaOtp("");
			setShowMfa(false);
			return true;
		} catch (error) {
			console.error("Failed to change password:", error);
			toast("Failed to change password", "error");
			return false;
		}
	});

	const onUpdatePassword = async (e: EventT<SubmitEvent, HTMLFormElement>) => {
		e.preventDefault();

		const auth = authState();
		if (!auth || auth.type !== "LoggedIn") {
			toast("You must be logged in to update your password", "error");
			return;
		}

		const pwdCheck = validatePassword(newPassword());
		if (!pwdCheck.valid) {
			setInputError((prev) => ({ ...prev, newPassword: pwdCheck.error ?? "Invalid password" }));
			return;
		}

		await updatePassword();
	};

	return (
		<div class="flex flex-col gap-4 w-full">
			<div class="flex items-center">
				<p class="text-xl text-white">Change Password</p>
			</div>
			<form
				onSubmit={onUpdatePassword}
				class="flex flex-col gap-4 items-center justify-between w-full h-full flex-1"
			>
				<div class="flex flex-col justify-between items-start gap-4 w-full">
					<InputWithLabel for="current-password" label="Current Password">
						<div>
							<PasswordInput
								id="current-password"
								value={oldPassword()}
								name="current-password"
								placeholder="Current Password"
								onInput={(e) => setOldPassword(e.currentTarget.value)}
							/>
							<FieldError message={inputError().oldPassword} for="current-password" />
						</div>
					</InputWithLabel>

					<InputWithLabel for="new-password" label="New Password">
						<div
							ref={setPasswordAnchor}
							onFocusIn={() => setShowPasswordStrength(true)}
							onFocusOut={(e) => {
								if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
									setShowPasswordStrength(false);
								}
							}}
						>
							<PasswordInput
								id="new-password"
								value={newPassword()}
								name="new-password"
								placeholder="New Password"
								onInput={(e) => {
									setNewPassword(e.currentTarget.value);
									setInputError((prev) => ({ ...prev, newPassword: "" }));
								}}
							/>
							<PasswordStrength
								password={newPassword}
								anchor={passwordAnchor}
								show={showPasswordStrength}
							/>
							<FieldError message={inputError().newPassword} for="new-password" />
						</div>
					</InputWithLabel>

					<div class="w-full">
						<InputWithLabel for="confirm-password" label="Confirm Password">
							<div>
								<PasswordInput
									id="confirm-password"
									value={confirmPassword()}
									name="confirm-password"
									placeholder="Confirm Password"
									onInput={(e) => setConfirmPassword(e.currentTarget.value)}
								/>
								<FieldError message={inputError().confirmPassword} for="confirm-password" />
							</div>
						</InputWithLabel>

						<Collapse when={showMfa()}>
							<InputWithLabel for="mfa-otp" label="MFA OTP" class="pt-4">
								<OtpInput
									outerClass="w-1/3"
									inputVariant="medium"
									otpDigits={() => mfaOtp().split("")}
									setOtpDigits={(digits) => setMfaOtp(digits.join(""))}
								/>
							</InputWithLabel>
						</Collapse>

						<Collapse when={!!inputError().error}>
							<div role="alert" class="pt-5">
								<Alert message={inputError().error} type="error" />
							</div>
						</Collapse>
					</div>
				</div>

				<div class="flex items-center justify-end w-full">
					<Button
						disabled={!oldPassword() || !newPassword() || newPassword() !== confirmPassword()}
						loading={isUpdating()}
						done={isUpdated()}
						type="submit"
						variant={ButtonVariant.Contained}
					>
						Update Password
					</Button>
				</div>
			</form>
		</div>
	);
};

export default ChangePasswordSection;
