import { linkOptions, useParams } from "@tanstack/solid-router";
import { HeadTab, PageContainerHead } from "~/components";

interface RoleHeaderProps {
	roleName?: string;
	workspaceName?: string;
	activeTab: "users" | "permissions";
}

const RoleHeader = (props: RoleHeaderProps) => {
	const params = useParams({ from: "/_logged-in/_workspaced/workspace/roles/$roleId" });

	return (
		<PageContainerHead
			breadcrumbs={[
				{
					label: "Workspace Settings",
					url: "/workspace",
				},
				{
					label: "Roles",
					url: "/workspace/roles",
				},
				{
					label: props.roleName,
					morphId: params().roleId,
				},
			]}
			subText={`Manage the ${props.roleName || ""} role settings, permissions, and assigned users.`}
			bottomContent={() => (
				<HeadTab
					group="role"
					tab={() => props.activeTab}
					tabItems={[
						{
							label: "Edit Permissions",
							value: "permissions",
							link: linkOptions({
								to: "/workspace/roles/$roleId",
								params: { roleId: params().roleId },
								search: { tab: "" },
							}),
						},
						{
							label: "Users",
							value: "users",
							link: linkOptions({
								to: "/workspace/roles/$roleId",
								params: { roleId: params().roleId },
								search: { tab: "users" },
							}),
						},
					]}
				/>
			)}
		/>
	);
};

export default RoleHeader;
