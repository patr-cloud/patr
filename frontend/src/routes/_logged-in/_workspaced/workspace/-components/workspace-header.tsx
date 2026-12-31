import { linkOptions, useLocation } from "@tanstack/solid-router";
import { JSX } from "solid-js";
import { ButtonVariant, HeadTab, Link, PageContainerHead } from "~/components";
import { useIsAllowed } from "~/hooks";

interface WorkspaceHeaderProps {
	workspaceName?: string;
	activeTab: "general" | "members" | "serviceAccounts" | "roles";
	/** Extra tab-specific header actions, rendered alongside the built-in ones. */
	actions?: () => JSX.Element;
}

const WorkspaceHeader = (props: WorkspaceHeaderProps) => {
	const location = useLocation();
	const canModifyRoles = useIsAllowed("modifyRoles", "edit");

	return (
		<PageContainerHead
			breadcrumbs={[
				{
					label: "Workspace Settings",
					url: props.activeTab !== "general" ? "/workspace" : undefined,
				},
				...(props.activeTab === "members"
					? [
							{
								label: "Members",
							},
						]
					: props.activeTab === "serviceAccounts"
						? [
								{
									label: "Service Accounts",
								},
							]
						: props.activeTab === "roles"
							? [
									{
										label: "Roles",
									},
								]
							: []),
			]}
			subText="Manage your workspace settings, members, service accounts, and roles."
			actions={() => (
				<>
					{props.actions?.()}
					{props.activeTab === "roles" && canModifyRoles() && !location().pathname.includes("/new") && (
						<Link href="/workspace/roles/new" buttonVariant={ButtonVariant.Plain} external={false}>
							Create New Role
						</Link>
					)}
				</>
			)}
			bottomContent={() => (
				<HeadTab
					group="workspace"
					tab={() => props.activeTab}
					tabItems={[
						{ label: "General", value: "general", link: linkOptions({ to: "/workspace" }) },
						{ label: "Members", value: "members", link: linkOptions({ to: "/workspace/members" }) },
						{
							label: "Service Accounts",
							value: "serviceAccounts",
							link: linkOptions({ to: "/workspace/service-accounts" }),
						},
						{ label: "Roles", value: "roles", link: linkOptions({ to: "/workspace/roles" }) },
					]}
				/>
			)}
		/>
	);
};

export default WorkspaceHeader;
