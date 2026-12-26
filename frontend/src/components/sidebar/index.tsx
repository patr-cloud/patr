import { Link, useLocation } from "@tanstack/solid-router";
import {
	FiHome,
	FiBox,
	FiCpu,
	FiGlobe,
	FiLock,
	FiSettings,
	FiChevronDown,
	FiChevronRight,
	FiPackage,
} from "solid-icons/fi";
import { Component, createSignal, For, lazy, Show } from "solid-js";
import { createIndicator } from "~/components/motion/indicator";
import { useSidebar } from "~/components/sidebar/context";
import { IS_CLOUD } from "~/utils/env";

// Lazy + IS_CLOUD-gated so Vite tree-shakes the switcher chunk out of
// self-hosted bundles entirely.
const WorkspaceSwitcher = IS_CLOUD ? lazy(() => import("~/components/sidebar/workspace-switcher")) : null;

interface SidebarItemProps {
	label: string;
	href?: string;
	icon: Component;
	children?: SidebarItemProps[];
}

/** Whether `pathname` is the item's own page or one below it, such as a deployment under Deployments. */
const isWithin = (href: string | undefined, pathname: string) =>
	!!href && (pathname === href || (href !== "/" && pathname.startsWith(`${href}/`)));

const SidebarItem = (props: SidebarItemProps & { hasMarker: boolean }) => {
	const location = useLocation();
	const [isOpen, setIsOpen] = createSignal(false);

	const isActive = () => {
		if (props.href) {
			return isWithin(props.href, location().pathname);
		}
		return props.children?.some((child) => child.href === location().pathname);
	};

	const handleClick = (e: MouseEvent) => {
		if (props.children) {
			e.preventDefault();
			setIsOpen(!isOpen());
		}
	};

	return (
		<div class="w-full">
			<Link
				to={props.href || "#"}
				title={props.label}
				data-active={!!isActive()}
				class={`relative interactive-flat focus-visible:-outline-offset-2 flex items-center justify-between px-4 py-3 md:px-2 md:justify-center lg:px-4 lg:justify-between text-sm font-medium border-r-2 ${
					isActive() ? "text-white" : "text-gray-400 hover:text-white hover:bg-white/5"
				} ${isActive() && !props.hasMarker ? "bg-primary/10 border-primary" : "border-transparent"}`}
				onClick={handleClick}
			>
				<div class="flex items-center gap-3 md:gap-0 lg:gap-3">
					<div class="w-4.5 h-4.5 flex items-center justify-center">
						<props.icon />
					</div>
					<span class="md:hidden lg:inline">{props.label}</span>
				</div>
				<Show when={props.children}>
					<div class="text-gray-500 md:hidden lg:block">
						{isOpen() ? <FiChevronDown /> : <FiChevronRight />}
					</div>
				</Show>
			</Link>
			<Show when={props.children && isOpen()}>
				<div class="bg-black/20 md:hidden lg:block">
					<For each={props.children}>
						{(child) => (
							<Link
								to={child.href || "#"}
								class={`interactive-flat flex items-center gap-3 pl-11 pr-4 py-2 text-sm ${
									location().pathname === child.href
										? "text-white bg-white/5"
										: "text-gray-400 hover:text-white hover:bg-white/5"
								}`}
							>
								<span>{child.label}</span>
							</Link>
						)}
					</For>
				</div>
			</Show>
		</div>
	);
};

const Sidebar: Component = () => {
	const sidebar = useSidebar();
	const [navRef, setNavRef] = createSignal<HTMLElement>();
	const marker = createIndicator(navRef);

	const items: SidebarItemProps[] = [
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

	return (
		<aside
			class={`fixed inset-y-0 left-0 z-40 w-64 md:static md:w-14 lg:w-64 md:h-full bg-secondary border-r border-white/5 flex flex-col transition-[translate] duration-200 ease-out-quint motion-reduce:transition-none md:translate-x-0 ${
				sidebar.isMobileOpen() ? "translate-x-0" : "-translate-x-full"
			}`}
		>
			<nav ref={setNavRef} class="relative flex-1 overflow-y-auto py-4">
				<Show when={marker()}>
					{(position) => (
						<span
							aria-hidden="true"
							class="absolute inset-x-0 top-0 bg-primary/10 border-r-2 border-primary transition-[translate] duration-200 ease-out-quint motion-reduce:transition-none"
							style={{ translate: `0 ${position().top}px`, height: `${position().height}px` }}
						/>
					)}
				</Show>
				<For each={items}>{(item) => <SidebarItem {...item} hasMarker={!!marker()} />}</For>
			</nav>

			{WorkspaceSwitcher && (
				<div class="block md:hidden lg:block p-4 border-t border-white/5">
					<WorkspaceSwitcher />
				</div>
			)}
		</aside>
	);
};

export default Sidebar;
