import { createSignal, onMount, onCleanup } from "solid-js";
import { IS_CLOUD } from "~/utils/env";

declare global {
	interface Window {
		turnstile?: {
			render: (
				container: HTMLElement,
				options: {
					sitekey: string;
					callback?: (token: string) => void;
					"expired-callback"?: () => void;
					"error-callback"?: () => void;
					theme?: "light" | "dark" | "auto";
					action?: string;
					size?: "normal" | "compact" | "flexible";
					appearance?: "always" | "execute" | "interaction-only";
				}
			) => string;
			reset: (widgetId: string) => void;
			remove: (widgetId: string) => void;
		};
	}
}

/**
 * Imperative handle on a rendered widget. A Turnstile token is single-use, so a
 * form calls `reset` after each request that sent one, to get a fresh token
 * for the next submit.
 */
export interface TurnstileHandle {
	reset: () => void;
}

interface TurnstileProps {
	ref?: (handle: TurnstileHandle) => void;
	onVerify: (token: string) => void;
	onExpire?: () => void;
	onError?: () => void;
	action?: string;
	theme?: "light" | "dark" | "auto";
	size?: "normal" | "compact" | "flexible";
	class?: string;
}

const Turnstile = (props: TurnstileProps) => {
	let containerRef: HTMLDivElement | undefined;
	const [widgetId, setWidgetId] = createSignal<string | null>(null);

	const tryRender = () => {
		if (!containerRef) return;

		if (window.turnstile) {
			const id = window.turnstile.render(containerRef, {
				sitekey: import.meta.env.VITE_TURNSTILE_SITE_KEY,
				callback: (token: string) => props.onVerify(token),
				"expired-callback": () => props.onExpire?.(),
				"error-callback": () => props.onError?.(),
				theme: props.theme ?? "dark",
				action: props.action,
				size: props.size ?? "flexible",
				// Stay invisible during the silent challenge; only surface the
				// interactive widget if Cloudflare decides this visitor needs it.
				appearance: "always",
			});
			setWidgetId(id);
		} else {
			// Turnstile script not loaded yet, retry
			setTimeout(tryRender, 100);
		}
	};

	onMount(() => {
		props.ref?.({
			reset: () => {
				const id = widgetId();
				if (id && window.turnstile) {
					window.turnstile.reset(id);
				}
			},
		});
		tryRender();
	});

	onCleanup(() => {
		const id = widgetId();
		if (id && window.turnstile) {
			try {
				window.turnstile.remove(id);
			} catch {
				// Widget might already be removed
			}
		}
	});

	return (
		<div class={`${props.class ?? ""} scale-90 origin-center`}>
			{/* As tall as the widget, which loads late and would otherwise make the form jump. */}
			<div ref={containerRef} class={IS_CLOUD ? "min-h-[71px]" : ""} />
		</div>
	);
};

export default Turnstile;
