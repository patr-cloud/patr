import { createFileRoute, useNavigate } from "@tanstack/solid-router";
import { Title } from "@solidjs/meta";
import { createSignal, onMount, Show } from "solid-js";
import type { SocialLoginSetupRequest, SocialLoginSetupResponse } from "~/bindings";
import { Alert, Button, Input, InputType, useToast } from "~/components";
import { ButtonVariant } from "~/utils/color";
import { createAsyncAction } from "~/hooks";
import { useFinishLogin } from "~/hooks/use-finish-login";
import { cloudOnly } from "~/utils/env";
import { httpRequest } from "~/utils/http-request";
import { searchString } from "~/utils/validation";
import GithubInviteRequired from "../-components/github-invite-required";

interface FieldErrors {
	firstName: string;
	lastName: string;
}

const emptyErrors: FieldErrors = {
	firstName: "",
	lastName: "",
};

const CompleteGithubSignup = () => {
	const finishLogin = useFinishLogin();
	const navigate = useNavigate();
	const toast = useToast();

	const search = Route.useSearch();

	const [firstName, setFirstName] = createSignal(search().firstName ?? "");
	const [lastName, setLastName] = createSignal(search().lastName ?? "");
	const [errors, setErrors] = createSignal<FieldErrors>({ ...emptyErrors });
	const [isInviteRequired, setIsInviteRequired] = createSignal(false);

	// Redirect to login if we arrive without a setup token
	onMount(() => {
		if (!search().setupToken) {
			toast("Invalid or expired GitHub sign-in session. Please try again.", "error");
			navigate({ to: "/login", replace: true });
		}
	});

	const clearError = (field: keyof FieldErrors) => {
		setErrors((prev) => ({ ...prev, [field]: "" }));
	};

	const validateInputs = (): boolean => {
		const newErrors = { ...emptyErrors };
		let valid = true;

		if (!firstName().trim()) {
			newErrors.firstName = "First name is required.";
			valid = false;
		}
		if (!lastName().trim()) {
			newErrors.lastName = "Last name is required.";
			valid = false;
		}
		setErrors(newErrors);
		return valid;
	};

	const { execute: submitSetup, isLoading } = createAsyncAction(async () => {
		if (!validateInputs()) return;

		const setupToken = search().setupToken;
		if (!setupToken) return;

		const body: SocialLoginSetupRequest = {
			setupToken,
			firstName: firstName(),
			lastName: lastName(),
		};

		const resp = await httpRequest<SocialLoginSetupResponse>("/api/auth/social-login/github/setup", {
			method: "POST",
			body: JSON.stringify(body),
		});

		if (resp.ok) {
			await finishLogin(resp.data);
		} else {
			switch (resp.data?.error) {
				case "inviteRequired":
					setIsInviteRequired(true);
					break;
				case "socialLoginFailed":
					toast("Your GitHub session has expired. Please sign in with GitHub again.", "error");
					navigate({ to: "/login", replace: true });
					break;
				default:
					toast("Error creating account: " + resp.statusText, "error");
					break;
			}
		}
	});

	return (
		<>
			<Title>Complete Profile | Patr</Title>

			<Show when={isInviteRequired()}>
				<GithubInviteRequired onRetry={() => setIsInviteRequired(false)} />
			</Show>

			<form
				hidden={isInviteRequired()}
				noValidate
				onSubmit={async (e) => {
					e.preventDefault();
					await submitSetup().catch(() => {
						toast("An unexpected error occurred. Please try again.", "error");
					});
				}}
				class="bg-secondary p-6 sm:p-12 rounded-sm shadow-2xl w-full max-w-128 relative z-10 border border-secondary-medium"
			>
				{/* Header */}
				<div class="mb-6">
					<h1 class="font-bold text-2xl text-white mb-2">Complete your profile</h1>
					<p class="text-gray-400 text-sm">
						Your details have been pre-filled from GitHub — feel free to edit them.
					</p>
				</div>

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

					<p class="mt-4 text-sm text-gray-400">
						Your account will be created with{" "}
						<span class="text-white">{search().email ?? "your GitHub email"}</span>
					</p>

					<p class="mt-3 text-xs text-gray-500 leading-relaxed">
						Already have a Patr account? Log in first, then connect GitHub from your profile's Connected
						Accounts section.
					</p>

					{/* Submit */}
					<div class="pt-8 w-full flex justify-end">
						<Button
							variant={ButtonVariant.Contained}
							class="py-4 text-base font-semibold px-8"
							type="submit"
							loading={isLoading}
							loadingContent={() => <span>Creating account...</span>}
						>
							Create Account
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

export const Route = createFileRoute("/_logged-out/sign-up/github")(
	cloudOnly({
		validateSearch: (
			search: Record<string, unknown>
		): {
			setupToken?: string;
			firstName?: string;
			lastName?: string;
			email?: string;
		} => ({
			setupToken: searchString(search.setupToken),
			firstName: searchString(search.firstName),
			lastName: searchString(search.lastName),
			email: searchString(search.email),
		}),
		component: CompleteGithubSignup,
	})
);
