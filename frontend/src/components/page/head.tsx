import { Link as RouterLink, LinkOptions } from "@tanstack/solid-router";
import { createSignal, For, Index, JSX, mergeProps, Show, untrack } from "solid-js";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";
import Link from "~/components/link";
import { createIndicator } from "~/components/motion/indicator";
import { morphTarget } from "~/components/motion/navigation";

export interface HeadTabProps {
	/** Additional CSS classes for the tab container */
	class?: MaybeAccessor<string>;
	/** Additional CSS classes for the tab buttons */
	buttonClass?: MaybeAccessor<string>;
	/** Tab */
	tab: MaybeAccessor<string>;
	/** Callback when tab changes */
	onTabChange?: (value: string) => void;
	/**
	 * For tabs that are separate routes, each rendering its own `HeadTab`: a name they
	 * share, so the underline slides between them. Must be a constant.
	 */
	group?: string;
	/** Tab Items */
	tabItems: Array<{
		/** Button Class */
		class?: MaybeAccessor<string>;
		/** The label of the tab */
		label: string;
		/** The value of the tab */
		value: string;
		/** OnClick handler for the tab */
		onClick?: (value: string) => void;
		/** Makes the tab a link to a route of its own. Build it with `linkOptions`. */
		link?: LinkOptions;
	}>;
}

const HeadTab = (rawProps: HeadTabProps) => {
	const props = mergeProps(
		{
			class: "",
			buttonClass: "",
		},
		rawProps
	);

	const [container, setContainer] = createSignal<HTMLElement>();
	// eslint-disable-next-line solid/reactivity -- a constant, see its docs
	const marker = createIndicator(container, props.group);

	const isActive = (value: string) => get(props.tab) === value;
	const tabClass = (item: HeadTabProps["tabItems"][number]) =>
		`interactive-flat shrink-0 pb-2 px-2 border-b-2 cursor-pointer ${
			isActive(item.value) ? "text-white" : "text-grey hover:text-white"
		} ${isActive(item.value) && !marker() ? "border-primary" : "border-transparent"} ${get(props.buttonClass)} ${get(item.class) || ""}`;

	return (
		<div ref={setContainer} class={`relative w-full text-white flex gap-4 overflow-x-auto ${get(props.class)}`}>
			<For each={props.tabItems}>
				{(item) => (
					<Show
						when={item.link}
						fallback={
							<button
								type="button"
								data-active={isActive(item.value)}
								aria-current={isActive(item.value) ? "true" : undefined}
								onClick={() => {
									if (item.onClick) {
										item.onClick(item.value);
									} else if (props.onTabChange) {
										props.onTabChange(item.value);
									}
								}}
								class={tabClass(item)}
							>
								{item.label}
							</button>
						}
					>
						{(link) => (
							<RouterLink
								{...link()}
								activeOptions={{ exact: true, includeSearch: true }}
								data-active={isActive(item.value)}
								class={tabClass(item)}
							>
								{item.label}
							</RouterLink>
						)}
					</Show>
				)}
			</For>
			<Show when={marker()}>
				{(position) => (
					<span
						aria-hidden="true"
						class="absolute left-0 bottom-0 h-0.5 w-px origin-left bg-primary transition-transform duration-200 ease-out-quint motion-reduce:transition-none"
						style={{ transform: `translateX(${position().left}px) scaleX(${position().width})` }}
					/>
				)}
			</Show>
		</div>
	);
};

type Breadcrumb = {
	/** Undefined while it's loading: a grey bar stands in for it, and the name fades in. */
	label: string | undefined;
	url?: string;
	/** The ID of the resource it names. The name then travels between here and the resource's list. */
	morphId?: string;
};

interface PageContainerHeadProps {
	/** Breadcrumbs to be displayed at the top of the header */
	breadcrumbs: Breadcrumb[];
	/** The sub text of the page head */
	subText: string;
	/** Additional CSS classes for the header */
	class?: string;
	/** Actions to be displayed in the right side of header */
	actions?: () => JSX.Element;
	/** Bottom content of the header, e.g. switchable tabs */
	bottomContent?: () => JSX.Element;
}

const PageContainerHead = (rawProps: PageContainerHeadProps) => {
	const props = mergeProps(
		{
			class: "",
		},
		rawProps
	);

	return (
		<>
			{/* `shrink-0`, not `h-full`: the head is a flex item and `height: 100%`
			  made it claim the whole container, leaving the body a few pixels once
			  a page stopped growing with its content. It only ever wanted its
			  natural height. */}
			<header class={`shrink-0 bg-secondary-light rounded-t-xs p-md py-md md:p-xl md:py-lg ${props.class}`}>
				<div class="mx-auto w-full max-w-300 flex flex-col items-start gap-3 md:flex-row md:justify-between md:items-center md:gap-2">
					<div class="flex flex-col gap-2 justify-start min-w-0 w-full md:w-auto">
						<div class="flex gap-4 items-center select-none flex-wrap">
							<Index each={props.breadcrumbs}>
								{(crumb, index) => {
									const wasLoading = untrack(() => !crumb().label);

									return (
										<>
											<Show when={index !== 0}>
												<span class="text-xl text-white">&gt;</span>
											</Show>

											<h1
												class={`text-xl ${crumb().url ? "text-primary cursor-pointer" : "text-white"}`}
											>
												<Show
													when={crumb().label}
													fallback={
														<span
															role="status"
															aria-label="Loading..."
															class="block h-6 w-40 rounded-xs bg-white/10 animate-fade-in-late"
														/>
													}
												>
													{(label) => (
														<Show
															when={crumb().url}
															fallback={
																<span
																	data-morph={
																		crumb().morphId &&
																		morphTarget("name", crumb().morphId!)
																	}
																	class={`inline-block ${wasLoading ? "animate-fade-in" : ""}`}
																>
																	{label()}
																</span>
															}
														>
															{(url) => <Link href={url()}>{label()}</Link>}
														</Show>
													)}
												</Show>
											</h1>
										</>
									);
								}}
							</Index>
						</div>

						<p class="text-grey text-xs">{props.subText}</p>
					</div>

					<div class="w-full md:w-auto flex flex-wrap gap-2">{props.actions?.()}</div>
				</div>
			</header>
			{props.bottomContent && (
				<div class="bg-secondary-light px-md md:px-xl">
					<div class="mx-auto w-full max-w-300 overflow-x-auto">{props.bottomContent?.()}</div>
				</div>
			)}
		</>
	);
};

export { HeadTab };
export default PageContainerHead;
