import { createEffect, createSignal, onCleanup, Show, untrack } from "solid-js";
import { Button, ButtonVariant, LoadingState, ModalContainer, OtpInput, useToast } from "~/components";
import { useAuthState } from "~/hooks";
import { useMfaSecretQuery } from "~/hooks/fetch";
import { mfaKeys } from "~/hooks/query-keys";
import { useQueryClient } from "@tanstack/solid-query";
import { httpRequest } from "~/utils/http-request";
import { VsRefresh } from "solid-icons/vs";

interface ModalContainerProps {
	isMfaEnabled: boolean;
	closeFn: (prev: boolean) => void;
	refetchUserInfo: () => void | Promise<unknown>;
}

const TwoFactorAuthModal = (props: ModalContainerProps) => {
	const [authState] = useAuthState();
	const toast = useToast();
	const queryClient = useQueryClient();

	const [otp, setOtp] = createSignal("");
	const [timeRemaining, setTimeRemaining] = createSignal(5 * 60); // 5 minutes in seconds
	const [isExpired, setIsExpired] = createSignal(false);

	// Settled when the dialog opens. Verifying flips the prop, and the dialog
	// must not turn into the opposite one while it closes.
	const isMfaEnabled = untrack(() => props.isMfaEnabled);

	const mfaQuery = useMfaSecretQuery(() => !isMfaEnabled);

	// Timer countdown
	createEffect(() => {
		if (isExpired()) return;

		const interval = setInterval(() => {
			setTimeRemaining((prev) => {
				if (prev <= 1) {
					setIsExpired(true);
					clearInterval(interval);
					return 0;
				}
				return prev - 1;
			});
		}, 1000);

		onCleanup(() => clearInterval(interval));
	});

	const formatTime = (seconds: number) => {
		const mins = Math.floor(seconds / 60);
		const secs = seconds % 60;
		return `${mins}:${secs.toString().padStart(2, "0")}`;
	};

	const handleReload = () => {
		setTimeRemaining(5 * 60);
		setIsExpired(false);
		queryClient.invalidateQueries({ queryKey: mfaKeys.all() });
	};

	const onVerifyOtp = async (e: Event) => {
		e.preventDefault();
		const auth = authState();

		if (!auth || auth.type !== "LoggedIn") {
			toast("You must be logged in to verify 2FA", "error");
			return;
		}

		const response = await httpRequest(`${import.meta.env.VITE_BASE_URL}/api/user/mfa`, {
			method: isMfaEnabled ? "DELETE" : "POST",
			body: JSON.stringify({ otp: otp() }),
		});

		if (!response.ok) {
			toast(`Failed to verify OTP: ${response.data.error || "Unknown error"}`, "error");
			props.closeFn(false);
			return;
		}

		toast(`Two-Factor Authentication ${isMfaEnabled ? "disabled" : "enabled"} successfully!`, "success");
		// Wait for the user-info query to refetch so the modal's parent
		// re-renders with the fresh `isMfaEnabled` value when it closes.
		await props.refetchUserInfo();
		props.closeFn(false);
	};

	return (
		<ModalContainer width="600px" closeFn={props.closeFn} class="flex flex-col gap-3 items-center">
			{
				/* Modal Title */
				isMfaEnabled ? (
					<h2 class="text-2xl font-semibold mb-4 text-primary">To Disable 2FA, Verify OTP</h2>
				) : (
					<h2 class="text-2xl font-semibold mb-4 text-primary">Secure Your Account</h2>
				)
			}
			{!isMfaEnabled && (
				<>
					<p class="text-center text-white">
						Scan the QR code below with your preferred authenticator app and then enter the provided one
						time code below
					</p>

					{/* Timer Display */}
					<div class="text-white text-sm font-medium">
						{isExpired() ? (
							<span class="text-error">QR Code Expired</span>
						) : (
							<span>Time remaining: {formatTime(timeRemaining())}</span>
						)}
					</div>

					<div class="border border-border-color p-4 rounded-xs min-h-66 min-w-66 flex justify-center items-center relative">
						{/* Checked through status first so a cold fetch doesn't suspend the page behind. */}
						<Show
							when={mfaQuery.isSuccess && mfaQuery.data}
							fallback={<LoadingState label="Loading QR Code..." size="inline" />}
						>
							<img
								class="animate-fade-in transition-[filter]"
								style={{
									height: "230px",
									filter: isExpired() ? "blur(8px)" : "none",
								}}
								width="auto"
								src={`data:image/png;base64,${mfaQuery.data?.qr || ""}`}
							/>
						</Show>
						{isExpired() && (
							<div class="absolute inset-0 flex items-center justify-center animate-fade-in">
								<Button
									variant={ButtonVariant.Contained}
									onClick={handleReload}
									class="z-10"
									aria-label="Reload QR code"
								>
									<VsRefresh size={48} />
								</Button>
							</div>
						)}
					</div>

					<div class="w-full flex items-center gap-2">
						<div class="h-px w-full bg-grey/20" />
						<span class="text-white">THEN</span>
						<div class="h-px w-full bg-grey/20" />
					</div>
				</>
			)}
			<form onSubmit={onVerifyOtp}>
				<OtpInput
					inputVariant="medium"
					otpDigits={() => otp().split("")}
					setOtpDigits={(digits) => setOtp(digits.join(""))}
				/>

				<Button
					variant={ButtonVariant.Contained}
					type="submit"
					class="mt-4 w-full"
					disabled={otp().length < 6 || isExpired()}
				>
					Verify
				</Button>
			</form>
		</ModalContainer>
	);
};

export default TwoFactorAuthModal;
