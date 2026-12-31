import { FiBox, FiCpu, FiGlobe, FiHome, FiLock, FiPackage, FiSettings } from "solid-icons/fi";
import { Component } from "solid-js";

export interface SidebarItemProps {
	label: string;
	href?: string;
	icon: Component;
	children?: SidebarItemProps[];
}

/** What's in the sidebar, from top to bottom. The motion between two pages follows this order too. */
export const SIDEBAR_ITEMS: SidebarItemProps[] = [
	{
		label: "Home",
		href: "/",
		icon: FiHome,
	},
	{
		label: "Runners",
		href: "/runners",
		icon: FiCpu,
	},
	{
		label: "Container Registry",
		icon: FiPackage,
		href: "/container-registry",
	},
	{
		label: "Deployments",
		href: "/deployments",
		icon: FiBox,
	},
	{
		label: "Domains",
		icon: FiGlobe,
		href: "/domains",
	},
	{
		label: "Secrets",
		icon: FiLock,
		href: "/secrets",
	},
	{
		label: "Workspace Settings",
		href: "/workspace",
		icon: FiSettings,
	},
];

/** Whether `pathname` is the item's own page or one below it, such as a deployment under Deployments. */
export const isWithin = (href: string | undefined, pathname: string) =>
	!!href && (pathname === href || (href !== "/" && pathname.startsWith(`${href}/`)));
