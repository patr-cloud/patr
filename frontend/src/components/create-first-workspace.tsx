import { Show } from "solid-js";
import Alert from "~/components/alert";
import Button from "~/components/button";
import Input, { InputType } from "~/components/input";
import { useToast } from "~/components/toast";
import { useCreateWorkspace } from "~/hooks/use-create-workspace";
import { ButtonVariant } from "~/utils/color";

interface CreateFirstWorkspaceProps {
	/** Whether there are invites above the form, which makes creating a workspace the second choice. */
	hasInvites: boolean;
}

/** The create-workspace form of the no-workspace screen. */
const CreateFirstWorkspace = (props: CreateFirstWorkspaceProps) => {
	const toast = useToast();
	const { workspaceName, setWorkspaceName, nameError, setNameError, isLoading, submit } = useCreateWorkspace();

	return (
		<form
			noValidate
			onSubmit={async (e: SubmitEvent) => {
				e.preventDefault();
				await submit().catch(() => toast("An unexpected error occurred. Please try again.", "error"));
			}}
			class="w-full flex flex-col items-start justify-start gap-3"
		>
			<div class="text-left">
				<h1 class={`font-bold text-white ${props.hasInvites ? "text-lg" : "text-2xl"}`}>
					{props.hasInvites ? "Or create your own workspace" : "Create your workspace"}
				</h1>
				<p class="text-gray-400 text-sm">Set up a workspace to get started with Patr.</p>
			</div>

			<div class="w-full">
				<div class="w-full mb-4">
					<Input
						type={InputType.Text}
						placeholder="Enter your workspace name"
						name="workspace-name"
						id="workspace-name"
						value={workspaceName}
						onInput={(e: Event) => {
							setWorkspaceName((e.currentTarget as HTMLInputElement).value);
							setNameError("");
						}}
						styleVariant="medium"
					/>
					<Show when={nameError()}>
						<div class="mt-1">
							<Alert message={nameError()} type="error" />
						</div>
					</Show>
				</div>

				<div class="flex items-center justify-end">
					<Button
						loading={isLoading()}
						loadingContent={() => <span>Creating...</span>}
						variant={props.hasInvites ? ButtonVariant.Outlined : ButtonVariant.Contained}
						class="w-full py-4 text-base font-semibold"
						type="submit"
					>
						Create Workspace
					</Button>
				</div>
			</div>
		</form>
	);
};

export default CreateFirstWorkspace;
