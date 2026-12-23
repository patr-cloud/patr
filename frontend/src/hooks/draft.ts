import { createEffect, createSignal, untrack, type Accessor } from "solid-js";

interface DraftOptions<T> {
	/** What is saved now, or `undefined` while it loads. */
	saved: Accessor<T | undefined>;
	/**
	 * What the draft belongs to, e.g. the workspace and the person being edited.
	 * Include the workspace: switching it doesn't navigate, so nothing warns
	 * about unsaved changes.
	 */
	key: Accessor<string>;
	/** The draft until `saved` has loaded. */
	initial: T;
	/** Whether two values would save the same thing. */
	isSame: (a: T, b: T) => boolean;
}

/**
 * An editable copy of something saved on the server, for forms that save with a
 * button.
 *
 * The draft follows `saved` while it is clean, so refetches land, and is left
 * alone while dirty, so a refetch never wipes an edit in progress. It never
 * outlives `key`: once that changes, the edits are dropped, because saving them
 * would write them to something else.
 */
const createDraft = <T>(options: DraftOptions<T>) => {
	const [baseline, setBaseline] = createSignal<T>(options.initial);
	const [draft, setDraft] = createSignal<T>(options.initial);

	const isDirty = () => !options.isSame(draft(), baseline());

	createEffect<string | undefined>((previousKey) => {
		const key = options.key();
		const next = options.saved() ?? options.initial;
		if (key === previousKey && untrack(isDirty)) return key;

		setBaseline(() => next);
		// Every refetch returns new objects. Replacing a draft that already says the
		// same would rebuild whatever renders it, and close an editor open in it.
		if (key !== previousKey || !options.isSame(untrack(draft), next)) setDraft(() => next);
		return key;
	});

	/** Throws the draft away, back to what is saved now. */
	const discard = () => {
		const next = untrack(options.saved) ?? options.initial;
		setBaseline(() => next);
		setDraft(() => next);
	};

	/** Marks the draft as saved, so it is clean until the next edit. */
	const markSaved = () => setBaseline(() => draft());

	return { draft, setDraft, isDirty, discard, markSaved };
};

export default createDraft;
