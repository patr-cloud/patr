import { debounce } from "@solid-primitives/scheduled";
import { createWS } from "@solid-primitives/websocket";
import { FiDownload, FiX } from "solid-icons/fi";
import { createEffect, createMemo, createSignal, For, onCleanup, onMount, Show, untrack } from "solid-js";
import { createStore, produce } from "solid-js/store";
import { useToast } from "~/components";
import IconButton from "~/components/icon-button";
import LogLine from "~/components/log-terminal/line";
import { useAuthState } from "~/hooks";
import { createQuery } from "~/hooks/create-query";
import { useLastWorkspaceId } from "~/hooks/state-hooks";
import { logKeys } from "~/hooks/query-keys";
import { httpRequest } from "~/utils/http-request";

interface LogTerminalProps {
	/** REST endpoint for fetching historical logs (without query params) */
	restUrl: string;
	/** WebSocket endpoint for live tail */
	wsUrl: string;
}

interface LogEntry {
	/**
	 * As the API sends it (`2026-11-27 10:00:00.123 +00:00:00`), and the only
	 * form it reads back, so it's passed through untouched.
	 */
	timestamp: string;
	log: string;
}

interface LogsResponse {
	logs: LogEntry[];
}

/** Identity of a log line, used to drop entries we already hold. */
const entryKey = (entry: LogEntry) => `${entry.timestamp}|${entry.log}`;

/** Debounce a value by `ms` milliseconds */
const useDebounce = (value: () => string, ms: number) => {
	const [debounced, setDebounced] = createSignal(value());
	const update = debounce((v: string) => setDebounced(v), ms);
	createEffect(() => update(value()));
	return debounced;
};

const LogTerminal = (props: LogTerminalProps) => {
	const [authState] = useAuthState();
	const [workspaceId] = useLastWorkspaceId();
	const toast = useToast();

	// --- State ---
	const [searchInput, setSearchInput] = createSignal("");
	const debouncedSearch = useDebounce(searchInput, 300);
	const [logs, setLogs] = createStore<LogEntry[]>([]);
	const [isLoadingMore, setIsLoadingMore] = createSignal(false);
	const [hasMoreLogs, setHasMoreLogs] = createSignal(true);
	const [isConnected, setIsConnected] = createSignal(false);
	// A memo so typing within a search doesn't count as a change of mode.
	const isSearching = createMemo(() => debouncedSearch().length > 0);

	// The server filters history by the search term
	// over REST, so that's fetched here, and the socket resumes after it.
	const searchLogsQuery = createQuery<LogsResponse>(() => {
		const auth = authState();
		const wsId = workspaceId();
		const search = debouncedSearch();
		return {
			queryKey: logKeys.initial(wsId ?? "", props.restUrl, search),
			enabled: !!wsId && !!auth && auth.type === "LoggedIn" && search.length > 0,
			meta: { errorMessage: "Failed to fetch logs" },
			queryFn: async () => {
				const params = new URLSearchParams();
				params.set("limit", "100");
				if (search) params.set("search", search);

				const response = await httpRequest<LogsResponse>(`${props.restUrl}?${params.toString()}`, {
					method: "GET",
				});

				if (!response.ok) {
					throw new Error(response.data.error);
				}

				return response.data;
			},
		};
	});

	// In search mode, the store holds the search results. A new term clears
	// it (its query has no data yet) until the results arrive.
	createEffect(() => {
		if (!isSearching()) return;
		const results = searchLogsQuery.data?.logs ?? [];
		setLogs(results);
		setHasMoreLogs(results.length >= 100);
		queueMicrotask(scrollToBottom);
	});

	// --- WebSocket ---
	createEffect(() => {
		// Re-runs, and so reconnects, when the URL or the mode changes.
		const wsUrl = props.wsUrl;

		if (isSearching()) {
			// Resume after the search results, so wait for them to land first.
			// Without them, the stream would open with the last 100 lines and
			// repeat results we're about to show.
			if (searchLogsQuery.data === undefined && !searchLogsQuery.isError) return;
		} else {
			// Entering the live view starts it afresh; the socket fills it.
			setLogs([]);
			setHasMoreLogs(true);
		}

		let ws: WebSocket;
		let reconnectTimer: ReturnType<typeof setTimeout>;
		let disposed = false;
		// Sockets in a row that closed soon after opening, as one the server
		// refuses does. Each waits twice as long before retrying, up to 30 s.
		let failedAttempts = 0;

		/** The stream URL, capped at as many past lines as the REST fetch takes. */
		const streamUrl = (startTime?: string) => {
			const params = new URLSearchParams({ limit: "100" });
			if (startTime) params.set("startTime", startTime);
			return `${wsUrl}?${params.toString()}`;
		};

		/**
		 * Where to start the tail. With nothing on screen, no `startTime`: the
		 * server opens with the newest 100 lines on record. Otherwise resume
		 * from the newest line we hold (a reconnect, or after search results),
		 * remembering the lines at that timestamp because Loki replays `start`
		 * inclusively.
		 */
		const tailStart = () =>
			untrack(() => {
				const seen = new Set<string>();
				const newest = logs[logs.length - 1];
				if (!newest) return { url: streamUrl(), seen };

				for (let i = logs.length - 1; i >= 0 && logs[i].timestamp === newest.timestamp; i--) {
					seen.add(entryKey(logs[i]));
				}
				return { url: streamUrl(newest.timestamp), seen };
			});

		const connect = () => {
			const { url, seen } = tailStart();
			ws = createWS(url);
			let openedAt: number | undefined;

			ws.addEventListener("open", () => {
				openedAt = Date.now();
				setIsConnected(true);
			});
			ws.addEventListener("close", () => {
				// A socket closed by cleanup can fire `close` after a newer one
				// is already live. Cleanup has set the state itself.
				if (disposed) return;
				setIsConnected(false);
				const stayedOpen = openedAt !== undefined && Date.now() - openedAt > 5_000;
				failedAttempts = stayedOpen ? 0 : failedAttempts + 1;
				reconnectTimer = setTimeout(connect, Math.min(500 * 2 ** failedAttempts, 30_000));
			});

			ws.addEventListener("message", (event) => {
				try {
					const message = JSON.parse(event.data);
					if (message?.type !== "LogData") return;
					const entries: LogEntry[] = message.logs ?? [];
					const search = debouncedSearch().toLowerCase();
					const fresh = entries.filter(
						(entry) =>
							!seen.has(entryKey(entry)) && (!isSearching() || entry.log.toLowerCase().includes(search))
					);
					if (fresh.length === 0) return;

					// The API sends each message in time order, so lines append.
					const wasAtBottom = isAtBottom();
					setLogs(
						produce((prev) => {
							prev.push(...fresh);
						})
					);

					if (wasAtBottom) {
						queueMicrotask(scrollToBottom);
					}
				} catch {
					// ignore malformed messages
				}
			});
		};

		connect();

		onCleanup(() => {
			disposed = true;
			clearTimeout(reconnectTimer);
			ws.close();
			setIsConnected(false);
		});
	});

	// --- Load more (auto-fetch on scroll to top) ---
	const loadMore = async () => {
		if (isLoadingMore() || !hasMoreLogs() || logs.length === 0) return;
		setIsLoadingMore(true);

		const params = new URLSearchParams();
		params.set("limit", "100");
		params.set("endTime", logs[0].timestamp);
		if (debouncedSearch()) {
			params.set("search", debouncedSearch());
		}

		const response = await httpRequest<LogsResponse>(`${props.restUrl}?${params.toString()}`, {
			method: "GET",
		});

		setIsLoadingMore(false);

		if (!response.ok) {
			toast("Failed to load more logs", "error");
			return;
		}

		const olderLogs = response.data.logs;
		if (olderLogs.length < 100) {
			setHasMoreLogs(false);
		}

		// Loki's `end` boundary can be inclusive and ISO-8601 round-tripping can
		// shave sub-millisecond precision, so the API may return entries we
		// already have. Dedupe against the existing oldest slice before
		// prepending — if nothing is new, stop paging.
		const existingKeys = new Set<string>();
		for (let i = 0; i < Math.min(logs.length, 200); i++) {
			existingKeys.add(entryKey(logs[i]));
		}
		const newOlderLogs = olderLogs.filter((entry) => !existingKeys.has(entryKey(entry)));

		if (newOlderLogs.length === 0) {
			setHasMoreLogs(false);
			return;
		}

		const scrollEl = scrollRef;
		const prevHeight = scrollEl?.scrollHeight ?? 0;
		const prevTop = scrollEl?.scrollTop ?? 0;

		setLogs(
			produce((prev) => {
				prev.unshift(...newOlderLogs);
			})
		);

		// Restore scroll position synchronously — SolidJS updates the DOM
		// immediately after the store change, so scrollHeight is already correct
		if (scrollEl) {
			scrollEl.scrollTop = prevTop + (scrollEl.scrollHeight - prevHeight);
		}
	};

	// --- Auto-scroll ---
	let scrollRef!: HTMLDivElement;
	const [isAtBottom, setIsAtBottom] = createSignal(true);

	const scrollToBottom = () => {
		if (scrollRef) scrollRef.scrollTop = scrollRef.scrollHeight;
	};

	const handleScroll = () => {
		if (!scrollRef) return;
		const atBottom = scrollRef.scrollHeight - scrollRef.scrollTop - scrollRef.clientHeight < 30;
		setIsAtBottom(atBottom);

		// Auto-fetch when scrolled to top
		if (scrollRef.scrollTop < 10 && hasMoreLogs() && !isLoadingMore()) {
			loadMore();
		}
	};

	onMount(() => queueMicrotask(scrollToBottom));

	const entryCount = () => logs.length;

	const downloadLogs = () => {
		if (logs.length === 0) return;
		const content = logs.map((entry) => `${entry.timestamp}\t${entry.log}`).join("\n");
		const blob = new Blob([content], { type: "text/plain" });
		const url = URL.createObjectURL(blob);
		const a = document.createElement("a");
		a.href = url;
		a.download = `logs-${new Date().toISOString().replace(/[:.]/g, "-")}.log`;
		document.body.appendChild(a);
		a.click();
		document.body.removeChild(a);
		URL.revokeObjectURL(url);
	};

	return (
		<div
			class="w-full flex flex-col overflow-hidden rounded-xs border border-border-color"
			style={{ height: "calc(100vh - 250px)" }}
		>
			{/* Header bar */}
			<div class="flex items-center gap-sm px-md py-xs bg-secondary-light border-b border-border-color shrink-0">
				{/* Status indicator */}
				<div class="shrink-0">
					<Show
						when={!isSearching()}
						fallback={
							<div class="flex items-center gap-xxs animate-fade-in">
								<span class="w-2 h-2 rounded-full bg-info" />
								<span class="text-xxs text-info font-medium">SEARCH</span>
							</div>
						}
					>
						<Show
							when={isConnected()}
							fallback={
								<div class="flex items-center gap-xxs animate-fade-in">
									<span class="w-2 h-2 rounded-full bg-warning" />
									<span class="text-xxs text-warning font-medium">CONNECTING</span>
								</div>
							}
						>
							<div class="flex items-center gap-xxs animate-fade-in">
								<span class="w-2 h-2 rounded-full bg-success animate-pulse" />
								<span class="text-xxs text-grey font-medium">LIVE</span>
							</div>
						</Show>
					</Show>
				</div>

				{/* Search input */}
				<div class="flex-1 relative">
					<input
						type="text"
						value={searchInput()}
						onInput={(e) => setSearchInput(e.currentTarget.value)}
						placeholder="Search logs..."
						class="w-full bg-secondary-medium border border-border-color rounded-xs px-sm py-1 text-xs font-log text-white/80 placeholder:text-white/40 focus:outline-none focus:border-primary/50"
					/>
					<Show when={searchInput().length > 0}>
						<IconButton
							label="Clear search"
							onClick={() => setSearchInput("")}
							class="absolute right-1 top-1/2 -translate-y-1/2 p-1!"
						>
							<FiX size={12} />
						</IconButton>
					</Show>
				</div>

				{/* Entry count */}
				<span class="text-xxs text-white/30 font-log shrink-0 tabular-nums">{entryCount()} entries</span>

				{/* Download button */}
				<button
					type="button"
					onClick={downloadLogs}
					disabled={entryCount() === 0}
					title="Download logs"
					aria-label="Download logs"
					class="interactive shrink-0 flex items-center gap-xxs p-1 text-xxs font-medium text-white/40 not-disabled:cursor-pointer not-disabled:hover:text-white/80 disabled:text-white/10 disabled:cursor-not-allowed"
				>
					<FiDownload size={14} />
					<span>Download logs</span>
				</button>
			</div>

			{/* Log body */}
			<div ref={scrollRef} onScroll={handleScroll} class="flex-1 overflow-auto bg-secondary py-xs">
				{/* Top sentinel — spinner or end-of-logs */}
				<Show when={logs.length > 0}>
					<div class="flex items-center justify-center py-sm">
						<Show
							when={hasMoreLogs()}
							fallback={
								<div class="flex items-center gap-xs">
									<span class="w-8 h-px bg-border-color" />
									<span class="text-xxs font-log text-white/20">Beginning of logs</span>
									<span class="w-8 h-px bg-border-color" />
								</div>
							}
						>
							<Show when={isLoadingMore()}>
								<div class="w-3.5 h-3.5 border-2 border-primary/30 border-t-primary rounded-full animate-spin" />
							</Show>
						</Show>
					</div>
				</Show>

				{/* Log lines */}
				<Show
					when={logs.length > 0}
					fallback={
						<div class="flex flex-col items-center justify-center h-32 gap-xs">
							<Show
								when={isSearching() ? !searchLogsQuery.isLoading : isConnected()}
								fallback={
									<div class="animate-fade-in-late">
										<div class="w-3.5 h-3.5 border-2 border-primary/30 border-t-primary rounded-full animate-spin" />
									</div>
								}
							>
								<Show
									when={isSearching()}
									fallback={
										<span class="text-xs text-grey/40 animate-fade-in-late">
											Waiting for log entries&hellip;
										</span>
									}
								>
									<span class="text-xs text-grey/40 animate-fade-in">
										No logs matching &lsquo;{debouncedSearch()}&rsquo;
									</span>
								</Show>
							</Show>
						</div>
					}
				>
					<For each={logs}>{(log) => <LogLine log={log} />}</For>
				</Show>
			</div>
		</div>
	);
};

export default LogTerminal;
