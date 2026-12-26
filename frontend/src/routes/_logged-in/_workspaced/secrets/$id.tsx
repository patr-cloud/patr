import { createFileRoute, useNavigate } from "@tanstack/solid-router";
import { useCachedRow } from "~/hooks/cached-row";
import { Title } from "@solidjs/meta";
import { useQueryClient } from "@tanstack/solid-query";
import { createEffect, createSignal, ErrorBoundary, Show, Suspense } from "solid-js";
import {
	DeleteModal,
	ErrorState,
	FieldError,
	LoadingState,
	PageContainer,
	PageContainerBody,
	PageContainerHead,
	ButtonVariant,
	Button,
	Input,
	InputType,
	PasswordInput,
	useToast,
	Label,
	fadeNextPage,
} from "~/components";
import { createAuthenticatedAction, createFormAction, useIsAllowed } from "~/hooks";
import { useSecretInfoQuery } from "~/hooks/fetch";
import { secretKeys } from "~/hooks/query-keys";
import { DeleteSecretResponse, UpdateSecretRequest, UpdateSecretResponse, Secret, WithId } from "~/bindings";
import { httpRequest } from "~/utils/http-request";
import { formatRelativeTime } from "~/utils/func";
import { requireUuidParam } from "~/utils/validation";
import UsedBy from "./-components/used-by";

const SecretDetailPage = () => {
	const params = Route.useParams();
	const navigate = useNavigate();
	const toast = useToast();
	const queryClient = useQueryClient();

	const secretInfoQuery = useSecretInfoQuery(() => params().id);
	// Not read while it's pending, which would suspend the whole page.
	const secretInfo = () => (secretInfoQuery.isPending ? undefined : secretInfoQuery.data?.secret);
	const cachedRow = useCachedRow<WithId<Secret>>(
		(wsId) => [...secretKeys.all(wsId), "list"],
		"secrets",
		() => params().id
	);
	const isDeleteAllowed = useIsAllowed("secret", "delete", () => params().id);
	const isEditAllowed = useIsAllowed("secret", "edit", () => params().id);

	const [name, setName] = createSignal<string>();
	const [value, setValue] = createSignal("");
	// The value can't be read back, so its field stays hidden until the user
	// asks to replace it.
	const [editingValue, setEditingValue] = createSignal(false);
	const [nameError, setNameError] = createSignal("");
	const [requestError, setRequestError] = createSignal("");

	// Seed the editable name once the secret info loads. Only once: the query
	// refetches whenever the window regains focus, and reseeding then would wipe
	// out a rename the user is in the middle of typing.
	createEffect(() => {
		const secretName = secretInfo()?.name;
		if (secretName !== undefined && name() === undefined) {
			setName(secretName);
		}
	});

	const { onSubmit, isLoading } = createFormAction(async ({ workspaceId: wsId }) => {
		const secretName = (name() ?? "").trim();

		if (!secretName) {
			setNameError("Name is required.");
			return;
		}

		const requestBody: UpdateSecretRequest = {
			name: secretName,
			value: editingValue() && value() ? value() : undefined,
		};

		const response = await httpRequest<UpdateSecretResponse>(
			`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/secret/${params().id}`,
			{
				method: "PATCH",
				body: JSON.stringify(requestBody),
			}
		);

		if (!response.ok) {
			setRequestError("Failed to update secret. Please try again.");
			return;
		}

		queryClient.invalidateQueries({ queryKey: secretKeys.detail(wsId, params().id) });
		queryClient.invalidateQueries({ queryKey: secretKeys.all(wsId) });
		setValue("");
		toast("Secret updated successfully", "success");
		navigate({ to: "/secrets" });
	});

	const { execute: onClickDelete, isLoading: deleteLoading } = createAuthenticatedAction(
		async ({ workspaceId: wsId }) => {
			const response = await httpRequest<DeleteSecretResponse>(
				`${import.meta.env.VITE_BASE_URL}/api/workspace/${wsId}/secret/${params().id}`,
				{ method: "DELETE" }
			);

			if (!response.ok) {
				console.error("Failed to delete secret:", response.data.error);
				if (response.data.error === "resourceInUse") {
					toast("Cannot delete secret: Secret is in use by deployment(s)", "error");
					return;
				}
				toast("Failed to delete secret", "error");
				return;
			}

			// Only mark them stale: refetching this page's queries now would 401, since
			// the secret is gone, and toast an error. The list refetches when it mounts.
			queryClient.invalidateQueries({ queryKey: secretKeys.all(wsId), refetchType: "none" });
			toast("Secret deleted successfully", "success");
			fadeNextPage();
			navigate({ to: "/secrets" });
		}
	);

	return (
		<>
			<Title>Secret | Patr</Title>
			{/* Bound to the viewport so that the "Used by" list scrolls on its own. */}
			<PageContainer fillViewport>
				<Show
					when={secretInfo() || !secretInfoQuery.isError}
					fallback={
						<ErrorState
							message={`Error loading secret: ${secretInfoQuery.error?.message}`}
							onRetry={() => secretInfoQuery.refetch()}
						/>
					}
				>
					<PageContainerHead
						breadcrumbs={[
							{
								label: "Secrets",
								url: "/secrets",
							},
							{
								label: secretInfo()?.name ?? cachedRow()?.name,
								morphId: params().id,
							},
						]}
						subText="View and update this secret."
						actions={() => (
							<Show when={isDeleteAllowed() && secretInfo()?.name}>
								<DeleteModal
									isLoading={deleteLoading()}
									title="Delete Secret"
									onClickDelete={(e) => {
										e.preventDefault();
										onClickDelete();
									}}
									resourceName={secretInfo()?.name ?? ""}
								/>
							</Show>
						)}
					/>
					<PageContainerBody class="flex flex-col">
						<ErrorBoundary
							fallback={(err, reset) => (
								<ErrorState message={`Error loading secret: ${err.message}`} onRetry={reset} />
							)}
						>
							<Suspense fallback={<LoadingState label="Loading secret..." />}>
								<Show when={secretInfo()} fallback={<LoadingState label="Loading secret..." />}>
									{(secret) => (
										<div class="flex flex-1 min-h-0 flex-col lg:flex-row gap-8 lg:items-stretch">
											<form
												noValidate
												onSubmit={onSubmit}
												class="flex-2 flex flex-col gap-8 w-full min-w-0 min-h-0 overflow-y-auto"
											>
												<div class="flex flex-col gap-4 w-full">
													<div class="flex gap-8 items-start w-full">
														<Label
															parentClass="flex-2 pt-2.5"
															for="secret-name"
															label="Name"
														/>
														<div class="flex-10 flex flex-col">
															<Input
																id="secret-name"
																name="secret-name"
																placeholder="OPENAI_API_KEY"
																type={InputType.Text}
																value={name() ?? ""}
																disabled={!isEditAllowed()}
																onInput={(e) => {
																	setName(e.currentTarget.value);
																	setNameError("");
																	setRequestError("");
																}}
															/>
															<FieldError message={nameError()} for="secret-name" />
														</div>
													</div>

													<div class="flex gap-8 items-start w-full">
														<Label parentClass="flex-2 pt-2.5" label="Created" />
														<p class="flex-10 text-white text-sm pt-2.5">
															{formatRelativeTime(secret().created)}
														</p>
													</div>

													<div class="flex gap-8 items-start w-full">
														<Label parentClass="flex-2 pt-2.5" label="Last updated" />
														<p class="flex-10 text-white text-sm pt-2.5">
															{formatRelativeTime(secret().lastUpdated)}
														</p>
													</div>

													<div class="flex gap-8 items-start w-full">
														<Label
															parentClass="flex-2 pt-2.5"
															for="secret-value"
															label="Value"
														/>
														<div class="flex-10 flex flex-col">
															<Show
																when={editingValue()}
																fallback={
																	<div class="flex items-center gap-4 pt-2.5 animate-fade-in">
																		<p class="text-grey text-sm">
																			The current value is hidden and can't be
																			viewed.
																			<Show when={isEditAllowed()}>
																				&nbsp;It stays unchanged unless you
																				update it.
																			</Show>
																		</p>
																		<Show when={isEditAllowed()}>
																			<Button
																				type="button"
																				variant={ButtonVariant.Plain}
																				onClick={() => setEditingValue(true)}
																				class="text-sm whitespace-nowrap cursor-pointer"
																			>
																				Update value
																			</Button>
																		</Show>
																	</div>
																}
															>
																<div class="animate-fade-in">
																	<PasswordInput
																		id="secret-value"
																		name="secret-value"
																		autocomplete="new-password"
																		placeholder="Enter the new value"
																		value={value()}
																		onInput={(e) => {
																			setValue(e.currentTarget.value);
																			setRequestError("");
																		}}
																	/>
																	<div class="flex items-center gap-4 mt-1">
																		<p class="text-grey text-xs">
																			Saving replaces the current value.
																			Deployments using this secret restart with
																			the new one.
																		</p>
																		<Button
																			type="button"
																			variant={ButtonVariant.Plain}
																			onClick={() => {
																				setEditingValue(false);
																				setValue("");
																			}}
																			class="text-xs whitespace-nowrap cursor-pointer"
																		>
																			Cancel
																		</Button>
																	</div>
																</div>
															</Show>
															<FieldError message={requestError()} />
														</div>
													</div>
												</div>

												<Show when={isEditAllowed()}>
													<div class="w-full flex justify-end">
														<Button
															variant={ButtonVariant.Contained}
															type="submit"
															loading={isLoading}
															loadingContent={() => <span>Saving...</span>}
														>
															Save Changes
														</Button>
													</div>
												</Show>
											</form>
											<UsedBy secretId={secret().id} secretName={secret().name} />
										</div>
									)}
								</Show>
							</Suspense>
						</ErrorBoundary>
					</PageContainerBody>
				</Show>
			</PageContainer>
		</>
	);
};

export const Route = createFileRoute("/_logged-in/_workspaced/secrets/$id")({
	beforeLoad: ({ params }) => requireUuidParam(params.id),
	component: SecretDetailPage,
});
