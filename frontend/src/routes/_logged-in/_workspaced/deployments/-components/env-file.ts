import { EnvironmentVariableValue } from "~/bindings";
import type { CodeEditorError } from "~/components";
import { VALID_KEY } from "./env-input";

/** The largest .env file that can be uploaded or opened. */
export const ENV_FILE_MAX_BYTES = 1024 * 1024;

/** Reads the escapes a double-quoted value can hold. */
const unescapeDoubleQuoted = (s: string): string =>
	s.replace(/\\(.)/g, (_, c) => {
		switch (c) {
			case "n":
				return "\n";
			case "r":
				return "\r";
			case "t":
				return "\t";
			case "\\":
				return "\\";
			case '"':
				return '"';
			default:
				return c;
		}
	});

/** Drops the first " #" (or "\t#") and everything after it. */
const stripInlineComment = (s: string): string => {
	const m = s.match(/\s+#.*$/);
	return m ? s.slice(0, m.index).trimEnd() : s.trimEnd();
};

/** A line whose value points at a secret, so the editor can mark it. */
export type EnvFileSecretLine = { line: number; secretId: string };

/** What a .env file's text holds: its variables, and what's wrong with it. */
export type ParsedEnvFile = {
	vars: Record<string, EnvironmentVariableValue>;
	errors: CodeEditorError[];
	secretLines: EnvFileSecretLine[];
};

/** How a secret is labelled on its line. */
export type EnvFileSecretLabel = { name?: string; url: string };

/** The secrets a `<secret:…>` can point at, by id and by lowercased name. */
export type EnvFileSecrets = { ids: ReadonlySet<string>; idByName: ReadonlyMap<string, string> };

/** An unquoted value that points at a secret: `<secret:name>` or `<secret:ID>`. */
const SECRET_REF = /^<secret:([^>]*)>$/;

/** A secret id, with or without hyphens. */
const UUID = /^(?:[0-9a-f]{32}|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})$/i;

/**
 * Whether a secret's name can stand in for its id on a line.
 *
 * - Only the characters the API allows in a name, so it reads back cleanly.
 * - Not shaped like an id, which the parser would try as an id first.
 */
const isWritableName = (name: string): boolean => /^[A-Za-z0-9\-_ .]+$/.test(name) && !UUID.test(name);

/** How a line names a secret: by name where it can, by id otherwise. */
export const secretRef = (name: string | undefined, id: string): string =>
	`<secret:${name && isWritableName(name) ? name : id}>`;

/**
 * Whether a value must be quoted to read back as itself.
 *
 * Unquoted, the parser trims it, splits it at line breaks, drops a `#` comment
 * after whitespace, strips a pair of surrounding quotes, and reads `<secret:…>`
 * as a reference.
 */
const needsQuotes = (value: string): boolean =>
	value !== value.trim() ||
	/[\r\n]/.test(value) ||
	/\s#/.test(value) ||
	/^["']/.test(value) ||
	value.startsWith("<secret:");

/** Double-quotes a value, escaping what `unescapeDoubleQuoted` reads back. */
const quote = (value: string): string =>
	`"${value
		.replace(/\\/g, "\\\\")
		.replace(/"/g, '\\"')
		.replace(/\n/g, "\\n")
		.replace(/\r/g, "\\r")
		.replace(/\t/g, "\\t")}"`;

/**
 * Writes variables as a .env file, one `KEY=value` per line.
 *
 * - A secret-backed one becomes `KEY=<secret:name>`, with a link to the secret
 *   in a trailing comment. The parser drops the comment, so it reads back as
 *   the same secret.
 * - It falls back to the id when the name isn't known or can't be written.
 * - The file ends in a newline, so there's an empty line for the next variable.
 */
export const serializeEnvFile = (
	vars: Record<string, EnvironmentVariableValue>,
	labelSecret: (secretId: string) => EnvFileSecretLabel
): string => {
	const lines = Object.entries(vars).map(([key, value]) => {
		if (typeof value === "string") return `${key}=${needsQuotes(value) ? quote(value) : value}`;
		const { name, url } = labelSecret(value.fromSecret);
		return `${key}=${secretRef(name, value.fromSecret)} # ${url}`;
	});
	return lines.length > 0 ? `${lines.join("\n")}\n` : "";
};

/** Reads a value: double-quoted, single-quoted or bare, noting whether it was quoted. */
const parseValue = (raw: string): { text: string; quoted: boolean } => {
	if (raw.length >= 2) {
		const first = raw[0];
		const last = raw[raw.length - 1];
		if (first === '"' && last === '"') return { text: unescapeDoubleQuoted(raw.slice(1, -1)), quoted: true };
		if (first === "'" && last === "'") return { text: raw.slice(1, -1), quoted: true };
	}
	return { text: stripInlineComment(raw), quoted: false };
};

/**
 * Reads a .env file typed in the editor.
 *
 * - Usual .env syntax: `#` comments, an optional `export `, quoted values.
 * - Keys follow `EnvInput`'s rule, so every saved key can round-trip.
 * - An unquoted `<secret:name>` or `<secret:ID>` points the key at one of
 *   `secrets`. An id is tried first; names ignore case, as they're unique per
 *   workspace regardless. Quoted, it's a plain string.
 * - Nothing is dropped silently: each bad line is reported instead.
 */
export const parseEnvFile = (text: string, secrets: EnvFileSecrets): ParsedEnvFile => {
	// A Map, so a key like `__proto__` is stored as a key.
	const vars = new Map<string, EnvironmentVariableValue>();
	const lineOfKey = new Map<string, number>();
	const errors: CodeEditorError[] = [];
	const secretLines: EnvFileSecretLine[] = [];

	text.split(/\r?\n/).forEach((rawLine, index) => {
		const line = index + 1;
		const trimmed = rawLine.trim();
		if (trimmed === "" || trimmed.startsWith("#")) return;

		const stripped = trimmed.startsWith("export ") ? trimmed.slice("export ".length).trimStart() : trimmed;
		const eq = stripped.indexOf("=");
		if (eq < 0) {
			errors.push({ line, message: "Expected KEY=value" });
			return;
		}

		const key = stripped.slice(0, eq).trim();
		if (key === "") {
			errors.push({ line, message: "Key required" });
			return;
		}
		if (!VALID_KEY.test(key)) {
			errors.push({ line, message: "Key can't contain spaces or =" });
			return;
		}

		const { text: raw, quoted } = parseValue(stripped.slice(eq + 1).trimStart());
		let value: EnvironmentVariableValue;
		let secretId: string | undefined;
		if (!quoted && raw.startsWith("<secret:")) {
			const ref = SECRET_REF.exec(raw)?.[1].trim();
			if (!ref) {
				errors.push({ line, message: "Expected <secret:name> or <secret:ID>" });
				return;
			}
			const asId = UUID.test(ref) ? ref.replace(/-/g, "").toLowerCase() : undefined;
			secretId = asId && secrets.ids.has(asId) ? asId : secrets.idByName.get(ref.toLowerCase());
			if (!secretId) {
				errors.push({
					line,
					message: asId
						? "No secret with this id in the workspace"
						: `No secret named "${ref}" in the workspace`,
				});
				return;
			}
			value = { fromSecret: secretId };
		} else if (raw === "") {
			errors.push({ line, message: "Value required" });
			return;
		} else if (raw.trim() === "" || raw.includes("\0")) {
			errors.push({ line, message: "Value can't be blank" });
			return;
		} else {
			value = raw;
		}

		const firstLine = lineOfKey.get(key);
		if (firstLine !== undefined) {
			errors.push({ line, message: `Duplicate key, already set on line ${firstLine}` });
			return;
		}
		lineOfKey.set(key, line);
		vars.set(key, value);
		if (secretId) secretLines.push({ line, secretId });
	});

	return { vars: Object.fromEntries(vars), errors, secretLines };
};

/** The key a line sets, or `undefined` for a blank, comment or malformed line. */
const keyOfLine = (rawLine: string): string | undefined => {
	const trimmed = rawLine.trim();
	if (trimmed === "" || trimmed.startsWith("#")) return undefined;
	const stripped = trimmed.startsWith("export ") ? trimmed.slice("export ".length).trimStart() : trimmed;
	const eq = stripped.indexOf("=");
	const key = eq < 0 ? "" : stripped.slice(0, eq).trim();
	return key === "" ? undefined : key;
};

/**
 * Merges an uploaded .env file into the editor's text, so saving gives what an
 * upload always has: the file's variables added to the existing ones.
 *
 * - A key already in `current` gets its line replaced, in place, with the
 *   file's line for it.
 * - Keys that are new are added at the end, before the trailing empty line.
 * - If the file sets a key twice, its last line wins.
 * - The file's malformed lines are added too, so the editor flags them.
 *   Its comments and blank lines are left out.
 */
export const mergeEnvText = (current: string, uploaded: string): string => {
	const fileLines = new Map<string, string>();
	const malformed: string[] = [];
	for (const rawLine of uploaded.split(/\r?\n/)) {
		const trimmed = rawLine.trim();
		if (trimmed === "" || trimmed.startsWith("#")) continue;
		const key = keyOfLine(trimmed);
		if (key === undefined) malformed.push(trimmed);
		else fileLines.set(key, trimmed);
	}

	const merged = new Set<string>();
	const lines = current.split(/\r?\n/).map((rawLine) => {
		const key = keyOfLine(rawLine);
		const replacement = key === undefined ? undefined : fileLines.get(key);
		if (key === undefined || replacement === undefined) return rawLine;
		merged.add(key);
		return replacement;
	});

	// Keep the trailing empty line last, after whatever is added.
	const trailing = lines.length > 0 && lines[lines.length - 1].trim() === "" ? lines.pop() : undefined;
	const added = [...[...fileLines].filter(([key]) => !merged.has(key)).map(([, line]) => line), ...malformed];
	const all = [...lines, ...added];
	return all.length > 0 ? `${all.join("\n")}\n` : (trailing ?? "");
};
