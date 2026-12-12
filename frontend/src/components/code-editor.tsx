import type * as MonacoApi from "monaco-editor/editor/editor.api";
import { createEffect, createSignal, onCleanup, onMount, Show } from "solid-js";
import { LoadingSpinner } from "~/components/loading-spinner";
import { get } from "~/utils/func";
import { MaybeAccessor } from "~/utils/types";

type Monaco = typeof MonacoApi;

/** A problem to underline in the editor. */
export type CodeEditorError = {
	/** 1-based, like the editor's gutter. */
	line: number;
	message: string;
};

/** A line to mark, with a background, a gutter icon and a hover. */
export type CodeEditorLineDecoration = {
	/** 1-based, like the editor's gutter. */
	line: number;
	/** Global CSS class for the line's background. */
	className?: string;
	/** Global CSS class for an icon in the gutter. */
	glyphClassName?: string;
	/** Markdown shown on hovering the line or its icon. */
	hover?: string;
};

/** A suggestion offered while typing. */
export type CodeEditorCompletion = {
	label: string;
	/** Inserted in place of the replaced range. Defaults to the label. */
	insertText?: string;
	/** What's typed is matched against this. Defaults to the label. */
	filterText?: string;
	/** Shown beside the label. */
	detail?: string;
	/** Picks the icon. */
	kind: "variable" | "reference";
};

/** What to suggest at a spot in a line, and the part of it picking one replaces. */
export type CodeEditorCompletions = {
	items: CodeEditorCompletion[];
	/** 0-based offsets into the line. */
	start: number;
	end: number;
};

/** What a parent can do to the editor once it's ready. */
export type CodeEditorHandle = {
	/** Replaces all the text as one edit, so undo brings the old text back. Then focuses the end. */
	replaceAll: (text: string) => void;
};

interface CodeEditorProps {
	/** The text shown. A change from outside replaces what the editor holds. */
	value: MaybeAccessor<string>;
	/** Fires with the full text on every edit. */
	onChange: (value: string) => void;
	/** Monaco language id: `plaintext` (the default) or `dotenv`. */
	language?: MaybeAccessor<string>;
	/** Lines to underline as errors. */
	errors?: MaybeAccessor<CodeEditorError[]>;
	/** Lines to mark. Passing this turns the gutter for icons on. */
	lineDecorations?: MaybeAccessor<CodeEditorLineDecoration[]>;
	/** Wraps long lines at the editor's width, indenting what wraps. */
	wordWrap?: boolean;
	/** Focuses the editor once it loads, with the cursor at the end. */
	autofocus?: boolean;
	/** Fires once the editor has loaded, with a handle to it. */
	onReady?: (handle: CodeEditorHandle) => void;
	/**
	 * Suggestions for a line, given the cursor's 0-based column. They show as
	 * you type a word, or a `completionTriggers` character, or on Ctrl+Space.
	 */
	completions?: (line: string, column: number) => CodeEditorCompletions | undefined;
	/** Characters that open the suggestions, besides word characters. */
	completionTriggers?: string[];
	/** CSS height of the editor. */
	height?: MaybeAccessor<string>;
	/** Accessible name for the editor's input. */
	ariaLabel?: string;
	/** Fires on Cmd+Enter (Ctrl+Enter off macOS) while the editor has focus. */
	onSubmit?: () => void;
}

/** Our dark theme, registered once with Monaco. */
const THEME = "patr-dark";

/** Monaco, loaded on first use. Shared so a second editor doesn't load it again. */
let monacoPromise: Promise<Monaco> | undefined;

/** Registers the `dotenv` language: `#` comments, keys, and `<secret:ID>` references. */
const registerDotenv = (monaco: Monaco) => {
	monaco.languages.register({ id: "dotenv" });
	// Lets Cmd+/ toggle a `#` comment.
	monaco.languages.setLanguageConfiguration("dotenv", { comments: { lineComment: "#" } });
	monaco.languages.setMonarchTokensProvider("dotenv", {
		tokenizer: {
			root: [
				[/^\s*#.*$/, "comment"],
				[/^(\s*)(export)(\s+)([^\s=]+)/, ["", "keyword", "", "variable"]],
				[/^\s*[^\s=#]+/, "variable"],
				[/<secret:[^>]*>/, "type"],
				[/"(?:[^"\\]|\\.)*"|'[^']*'/, "string"],
				[/\s+#.*$/, "comment"],
			],
		},
	});
};

/**
 * Loads Monaco and sets it up once: its worker, languages and our theme.
 *
 * - Only the editor core and the features below are imported, not the
 *   bundled language services.
 * - Only called from `onMount`, so the server never imports Monaco.
 */
const loadMonaco = (): Promise<Monaco> => {
	monacoPromise ??= Promise.all([
		import("monaco-editor/editor/editor.api"),
		import("monaco-editor/editor/editor.worker?worker"),
		// Editor features, which the core leaves out. Codicons are their icons.
		import("monaco-editor/features/codicon/register"),
		import("monaco-editor/features/hover/register"),
		import("monaco-editor/features/links/register"),
		import("monaco-editor/features/comment/register"),
		import("monaco-editor/features/find/register"),
		import("monaco-editor/features/contextmenu/register"),
		import("monaco-editor/features/clipboard/register"),
		// The suggestions popup. No `features/` entry loads it.
		import("monaco-editor/editor/contrib/suggest/browser/suggestController"),
		// Marks invisible and look-alike characters. It also starts Monaco's
		// worker service, which is what finds links.
		import("monaco-editor/features/unicodeHighlighter/register"),
	]).then(([monaco, { default: EditorWorker }]) => {
		globalThis.MonacoEnvironment = { getWorker: () => new EditorWorker() };
		registerDotenv(monaco);
		// Monaco only takes hex, so these mirror the tokens in `app.css`.
		monaco.editor.defineTheme(THEME, {
			base: "vs-dark",
			inherit: true,
			rules: [
				{ token: "comment", foreground: "8b879c", fontStyle: "italic" },
				{ token: "keyword", foreground: "8b879c" },
				{ token: "variable", foreground: "a5c5ff" },
				{ token: "type", foreground: "f89b41" },
				{ token: "string", foreground: "e8e6f0" },
			],
			colors: {
				"editor.background": "#0d0526",
				"editorCursor.foreground": "#f89b41",
				"editor.selectionBackground": "#f89b4140",
				"editor.lineHighlightBackground": "#ffffff0a",
				"editorLineNumber.foreground": "#ffffff66",
				"editorLineNumber.activeForeground": "#f89b41",
			},
		});
		return monaco;
	});
	return monacoPromise;
};

/** A Monaco code editor, loaded lazily in the browser. */
const CodeEditor = (props: CodeEditorProps) => {
	let container: HTMLDivElement | undefined;
	let disposed = false;
	let completionProvider: MonacoApi.IDisposable | undefined;
	const [monaco, setMonaco] = createSignal<Monaco>();
	const [editor, setEditor] = createSignal<MonacoApi.editor.IStandaloneCodeEditor>();

	onMount(async () => {
		const loaded = await loadMonaco();
		// Unmounted while Monaco was loading.
		if (disposed || !container) return;

		const instance = loaded.editor.create(container, {
			value: get(props.value),
			language: get(props.language) ?? "plaintext",
			theme: THEME,
			ariaLabel: props.ariaLabel,
			automaticLayout: true,
			minimap: { enabled: false },
			scrollBeyondLastLine: false,
			fontFamily: '"SUSE Mono", monospace',
			fontSize: 13,
			tabSize: 4,
			glyphMargin: props.lineDecorations !== undefined,
			wordWrap: props.wordWrap ? "on" : "off",
			wrappingIndent: "indent",
			// Monaco otherwise suggests any word it has seen in the file.
			wordBasedSuggestions: "off",
		});
		// An event handler: it reads the latest `onChange` on every edit.
		// eslint-disable-next-line solid/reactivity
		instance.onDidChangeModelContent(() => props.onChange(instance.getValue()));
		// Replaces Monaco's own Cmd+Enter, which inserts a line below.
		if (props.onSubmit) {
			instance.addAction({
				id: "code-editor.submit",
				label: "Submit",
				keybindings: [loaded.KeyMod.CtrlCmd | loaded.KeyCode.Enter],
				run: () => props.onSubmit?.(),
			});
		}
		// Providers are per language, not per editor, so this one only answers
		// for its own editor's text.
		if (props.completions) {
			completionProvider = loaded.languages.registerCompletionItemProvider(get(props.language) ?? "plaintext", {
				triggerCharacters: props.completionTriggers,
				provideCompletionItems: (model, position) => {
					if (model !== instance.getModel()) return { suggestions: [] };
					const line = model.getLineContent(position.lineNumber);
					const found = props.completions?.(line, position.column - 1);
					if (!found) return { suggestions: [] };
					const range = new loaded.Range(
						position.lineNumber,
						found.start + 1,
						position.lineNumber,
						found.end + 1
					);
					return {
						suggestions: found.items.map((item) => ({
							label: item.label,
							insertText: item.insertText ?? item.label,
							filterText: item.filterText,
							detail: item.detail,
							kind:
								item.kind === "reference"
									? loaded.languages.CompletionItemKind.Reference
									: loaded.languages.CompletionItemKind.Variable,
							range,
						})),
					};
				},
			});
		}

		setMonaco(loaded);
		setEditor(instance);

		const focusEnd = () => {
			const model = instance.getModel();
			if (!model) return;
			const lastLine = model.getLineCount();
			instance.setPosition({ lineNumber: lastLine, column: model.getLineMaxColumn(lastLine) });
			instance.revealLine(lastLine);
			instance.focus();
		};
		if (props.autofocus) focusEnd();
		props.onReady?.({
			replaceAll: (text) => {
				const model = instance.getModel();
				if (!model) return;
				instance.pushUndoStop();
				instance.executeEdits("code-editor", [{ range: model.getFullModelRange(), text }]);
				instance.pushUndoStop();
				focusEnd();
			},
		});
	});

	onCleanup(() => {
		disposed = true;
		completionProvider?.dispose();
		const instance = editor();
		instance?.getModel()?.dispose();
		instance?.dispose();
	});

	// Push a new value in from outside. The editor's own edits come back
	// through `value` unchanged, so they're skipped.
	createEffect(() => {
		const instance = editor();
		const value = get(props.value);
		if (instance && value !== instance.getValue()) instance.setValue(value);
	});

	createEffect(() => {
		const loaded = monaco();
		const model = editor()?.getModel();
		if (!loaded || !model) return;
		const lastLine = model.getLineCount();
		loaded.editor.setModelMarkers(
			model,
			"code-editor",
			(get(props.errors) ?? []).map((error) => {
				const line = Math.min(error.line, lastLine);
				return {
					severity: loaded.MarkerSeverity.Error,
					message: error.message,
					startLineNumber: line,
					startColumn: 1,
					endLineNumber: line,
					endColumn: model.getLineMaxColumn(line),
				};
			})
		);
	});

	// Created with the editor, and disposed with it.
	let decorations: MonacoApi.editor.IEditorDecorationsCollection | undefined;
	createEffect(() => {
		const loaded = monaco();
		const instance = editor();
		const model = instance?.getModel();
		if (!loaded || !instance || !model) return;
		decorations ??= instance.createDecorationsCollection();
		const lastLine = model.getLineCount();
		decorations.set(
			(get(props.lineDecorations) ?? []).flatMap((decoration) => {
				const line = Math.min(decoration.line, lastLine);
				const range = new loaded.Range(line, 1, line, 1);
				const hover = decoration.hover ? { value: decoration.hover } : undefined;
				// Two parts: the background spans every row a wrapped line takes,
				// while the icon, not being whole-line, sits on its first row only.
				return [
					{ range, options: { isWholeLine: true, className: decoration.className, hoverMessage: hover } },
					{
						range,
						options: { glyphMarginClassName: decoration.glyphClassName, glyphMarginHoverMessage: hover },
					},
				];
			})
		);
	});

	return (
		<div
			class="relative w-full border border-border-color rounded-xs overflow-hidden bg-secondary"
			style={{ height: get(props.height) ?? "400px" }}
		>
			<div ref={container} class="w-full h-full" />
			<Show when={!editor()}>
				<div class="absolute inset-0 flex items-center justify-center text-grey">
					<LoadingSpinner />
				</div>
			</Show>
		</div>
	);
};

export default CodeEditor;
