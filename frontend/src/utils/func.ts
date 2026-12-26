import type { ResourceTypeName } from "~/bindings/ResourceTypeName";
import { Accessor, JSX } from "solid-js";
import { ButtonVariant, ButtonVariantEnum, Color } from "~/utils/color";
import { ActionTypes, ResourceTypes } from "~/utils/types";

const resourceActionMap: Record<ResourceTypes, ActionTypes[]> = {
	billing: ["view", "edit", "makePayment"],
	containerRegistryRepository: ["create", "edit", "delete", "view", "push", "pull", "deleteManifest"],
	deployment: ["view", "edit", "create", "delete", "start", "stop"],
	domain: ["view", "add", "verify", "delete"],
	managedURL: ["view", "edit", "delete", "add", "verify"],
	runner: ["view", "edit", "create", "delete", "regenerateToken"],
	secret: ["view", "edit", "create", "delete"],
	serviceAccount: ["view", "edit", "create", "delete", "regenerateToken"],
	viewRoles: [],
	modifyRoles: [],
	editWorkspace: [],
};

/**
 * Resource types that have no per-resource actions (e.g. viewRoles, modifyRoles, editWorkspace).
 * Derived dynamically from resourceActionMap — any type with an empty actions array is workspace-level.
 */
const workspaceLevelResourceTypes = new Set(
	Object.entries(resourceActionMap)
		.filter(([_, actions]) => actions.length === 0)
		.map(([type]) => type)
);

/**
 * Mapping of (resourceType, action) pairs that are workspace-scoped — i.e. not dependent on a
 * specific resource ID. These permissions are granted at the workspace level.
 */
const workspaceScopedActions: Record<string, string[]> = {
	billing: ["view", "edit", "makePayment"],
	containerRegistryRepository: ["create"],
	deployment: ["create"],
	domain: ["add"],
	managedURL: ["add"],
	runner: ["create"],
	secret: ["create"],
	serviceAccount: ["create"],
};

/**
 * Returns true if the given (resourceType, action) pair is workspace-scoped,
 * meaning it is NOT dependent on a specific resource ID.
 */
function isWorkspaceScoped(resourceType: string, action: string): boolean {
	const actions = workspaceScopedActions[resourceType];
	return !!actions && actions.includes(action);
}

const resourceTypes = [
	"billing",
	"containerRegistryRepository",
	"deployment",
	"domain",
	"managedURL",
	"runner",
	"secret",
	"serviceAccount",
	"viewRoles",
	"modifyRoles",
	"editWorkspace",
];

const userActionTypes = [
	"view",
	"edit",
	"makePayment",
	"create",
	"delete",
	"push",
	"pull",
	"deleteManifest",
	"backup",
	"restore",
	"start",
	"stop",
	"add",
	"verify",
	"regenerateToken",
	"upload",
];

const get = <T>(v: T | Accessor<T>): T => (typeof v === "function" ? (v as Accessor<T>)() : v);

const Jsx = (element: JSX.Element) => {
	return () => element;
};

function Uuid(value: string) {
	return value.replaceAll("-", "");
}

function variantBgClass(styleVariant: string) {
	switch (styleVariant) {
		case "light":
			return "bg-secondary-light";
		case "medium":
			return "bg-secondary-medium";
		case "dark":
			return "bg-secondary-dark";
		default:
			return "bg-secondary-light";
	}
}

const getColorClasses = (color: Color) => {
	switch (color) {
		case Color.Primary:
			return {
				border: "border-primary",
				hoverBorder: "not-disabled:hover:border-primary",
				text: "text-primary",
				hoverText: "not-disabled:hover:text-primary",
				hoverBg: "not-disabled:hover:bg-primary",
				bg: "bg-primary",
			};
		case Color.Secondary:
			return {
				border: "border-secondary",
				hoverBorder: "not-disabled:hover:border-secondary",
				text: "text-secondary",
				hoverText: "not-disabled:hover:text-secondary",
				hoverBg: "not-disabled:hover:bg-secondary",
				bg: "bg-secondary",
			};
		case Color.Grey:
			return {
				border: "border-grey",
				hoverBorder: "not-disabled:hover:border-grey",
				text: "text-grey",
				hoverText: "not-disabled:hover:text-grey",
				hoverBg: "not-disabled:hover:bg-grey",
				bg: "bg-grey",
			};
		case Color.Success:
			return {
				border: "border-success",
				hoverBorder: "not-disabled:hover:border-success",
				text: "text-success",
				hoverText: "not-disabled:hover:text-success",
				hoverBg: "not-disabled:hover:bg-success",
				bg: "bg-success",
			};
		case Color.Error:
			return {
				border: "border-error",
				hoverBorder: "not-disabled:hover:border-error",
				text: "text-error",
				hoverText: "not-disabled:hover:text-error",
				hoverBg: "not-disabled:hover:bg-error",
				bg: "bg-error",
			};
		case Color.Warning:
			return {
				border: "border-warning",
				hoverBorder: "not-disabled:hover:border-warning",
				text: "text-warning",
				hoverText: "not-disabled:hover:text-warning",
				hoverBg: "not-disabled:hover:bg-warning",
				bg: "bg-warning",
			};
		case Color.Black:
			return {
				border: "border-black",
				hoverBorder: "not-disabled:hover:border-black",
				text: "text-black",
				hoverText: "not-disabled:hover:text-black",
				hoverBg: "not-disabled:hover:bg-black",
				bg: "bg-black",
			};
		case Color.White:
			return {
				border: "border-white",
				hoverBorder: "not-disabled:hover:border-white",
				text: "text-white",
				hoverText: "not-disabled:hover:text-white",
				hoverBg: "not-disabled:hover:bg-white",
				bg: "bg-white",
			};
		case Color.Info:
			return {
				border: "border-info",
				hoverBorder: "not-disabled:hover:border-info",
				text: "text-info",
				hoverText: "not-disabled:hover:text-info",
				hoverBg: "not-disabled:hover:bg-info",
				bg: "bg-info",
			};
		case Color.Disabled:
			return {
				border: "border-disabled",
				hoverBorder: "not-disabled:hover:border-disabled",
				text: "text-disabled",
				hoverText: "not-disabled:hover:text-disabled",
				hoverBg: "not-disabled:hover:bg-disabled",
				bg: "bg-disabled",
			};
		default:
			return { border: "", hoverBorder: "", text: "", hoverText: "", hoverBg: "", bg: "" };
	}
};

/** The look of a button, shared by `Button` and by links that look like one. */
const buttonVariantClass = (variant: ButtonVariantEnum, color: Color) => {
	const colors = getColorClasses(color);
	const base = "interactive disabled:opacity-50 disabled:cursor-not-allowed not-disabled:cursor-pointer";

	switch (variant) {
		case ButtonVariant.Outlined:
			return `${base} border-2 ${colors.border} py-xs px-md ${colors.text} rounded-xs ${colors.hoverBg} not-disabled:hover:text-secondary`;
		case ButtonVariant.Plain:
			return `${base} bg-transparent ${colors.text} not-disabled:hover:opacity-75`;
		case ButtonVariant.Contained:
			return `${base} ${colors.bg} text-secondary py-xs px-md rounded-xs font-thin border-2 ${colors.border} \
				${colors.hoverBorder} not-disabled:hover:bg-transparent ${colors.hoverText}`;
	}
};

// Helper to parse permission names like "deployment::view" into { resourceType: "deployment", action: "view" }
const parsePermissionName = (name: string) => {
	const parts = name.split("::");
	return {
		resourceType: parts[0] || "",
		permission: parts[1] || "",
	};
};

const parseCamelCase = (str: string) => {
	return str.replace(/([a-z])([A-Z])/g, "$1 $2").replace(/^./, (char) => char.toUpperCase());
};

const safelyParseJSON = <T>(jsonString: string): T | undefined => {
	try {
		return JSON.parse(jsonString) as T;
	} catch (error) {
		console.error("Error parsing JSON string:", error);
		return undefined;
	}
};

/**
 * Every resource type, mapped to the workspace-scoped path segment that lists
 * it — or `null` for the ones with no list endpoint, which therefore can't be
 * scoped to.
 *
 * Deliberately a total `Record` over the generated `ResourceTypeName` rather
 * than a `Record<string, string>`: adding a variant on the Rust side
 * regenerates the binding and breaks this file's typecheck until it is
 * handled here. The loose version silently returned `undefined` for anything
 * new, which the scope picker reads as "not scopeable" — a permission quietly
 * losing the ability to be narrowed, with nothing failing anywhere.
 */
const RESOURCE_LIST_ENDPOINTS: Record<ResourceTypeName, string | null> = {
	deployment: "deployment",
	containerRegistryRepository: "container-registry",
	runner: "runner",
	secret: "secret",
	domain: "domain",
	managedURL: "managed-url",
	serviceAccount: "service-account",
	// Not scopeable. A workspace is the scope's own boundary, and neither
	// projects nor roles are things a permission is granted *on*.
	workspace: null,
	project: null,
	role: null,
};

const isResourceTypeName = (type: string): type is ResourceTypeName =>
	Object.prototype.hasOwnProperty.call(RESOURCE_LIST_ENDPOINTS, type);

/** The list endpoint for a resource type, or undefined if it has none. */
const getResourceEndpoint = (type: string): string | undefined =>
	isResourceTypeName(type) ? (RESOURCE_LIST_ENDPOINTS[type] ?? undefined) : undefined;

/**
 * The URL a managed URL serves, the way the API names it: the `@` sub-domain
 * is the domain itself, and the path is left out when it is `/`. Without a
 * path this is just the host.
 */
const managedUrlName = (subDomain: string, domainName: string, path: string = "/"): string =>
	`${subDomain === "@" ? "" : `${subDomain}.`}${domainName}${path === "/" ? "" : path}`;

const convertFileToBase64 = (file: File): Promise<string> => {
	return new Promise((resolve, reject) => {
		const reader = new FileReader();

		reader.onload = () => {
			const result = reader.result;

			if (result && typeof result === "string") {
				// Remove the data URL prefix to get just the base64 string
				const b64String = result.replace(/^data:.+;base64,/, "");

				resolve(b64String);
			} else {
				reject("Failed to read file");
			}
		};
		reader.onerror = () => reject("Error reading file");
		reader.readAsDataURL(file);
	});
};

/**
 * Parses a date string or Date object into a valid Date.
 * Handles formats like "2026-02-06 21:54:25.712709 +00:00:00" from the API.
 */
const parseDate = (date: Date | string): Date | null => {
	if (date instanceof Date) {
		return isNaN(date.getTime()) ? null : date;
	}

	// Handle format like "2026-02-06 21:54:25.712709 +00:00:00"
	// Convert to ISO format: replace space with 'T' and fix timezone
	const isoString = date.replace(" ", "T").replace(/\s*\+(\d{2}):(\d{2}):\d{2}$/, "+$1:$2");
	const parsed = new Date(isoString);

	return isNaN(parsed.getTime()) ? null : parsed;
};

/**
 * Formats a date as a relative time string (e.g., "just now", "5 minutes ago").
 */
const formatRelativeTime = (date: Date | string): string => {
	const d = parseDate(date);

	if (!d) {
		return "Unknown";
	}

	const now = new Date();
	const diffMs = now.getTime() - d.getTime();
	const diffSec = Math.floor(diffMs / 1000);
	const diffMin = Math.floor(diffSec / 60);
	const diffHour = Math.floor(diffMin / 60);
	const diffDay = Math.floor(diffHour / 24);

	if (diffSec < 60) return "Just now";
	if (diffMin < 60) return `${diffMin} minute${diffMin !== 1 ? "s" : ""} ago`;
	if (diffHour < 24) return `${diffHour} hour${diffHour !== 1 ? "s" : ""} ago`;
	if (diffDay < 30) return `${diffDay} day${diffDay !== 1 ? "s" : ""} ago`;

	return d.toLocaleDateString();
};

const formatSize = (bytes: bigint | string | undefined): string => {
	if (!bytes) return "0 B";

	const numBytes = typeof bytes === "bigint" ? Number(bytes) : Number(bytes);

	if (isNaN(numBytes) || numBytes === 0) return "0 B";

	const units = ["B", "KB", "MB", "GB", "TB", "PB"];
	const k = 1024;
	const i = Math.floor(Math.log(numBytes) / Math.log(k));

	const size = (numBytes / Math.pow(k, i)).toFixed(2);
	return `${size} ${units[i]}`;
};

/**
 * Formats a date for display in tooltips with a shorter format.
 */
const formatDate = (date: Date | string): string => {
	const d = parseDate(date);

	if (!d) {
		return "N/A";
	}

	return d.toLocaleString("en-US", {
		year: "numeric",
		month: "short",
		day: "numeric",
		hour: "2-digit",
		minute: "2-digit",
		second: "2-digit",
	});
};

export {
	get,
	Jsx,
	Uuid,
	variantBgClass,
	getColorClasses,
	buttonVariantClass,
	parseCamelCase,
	parsePermissionName,
	getResourceEndpoint,
	managedUrlName,
	convertFileToBase64,
	safelyParseJSON,
	resourceActionMap,
	resourceTypes,
	userActionTypes,
	workspaceLevelResourceTypes,
	isWorkspaceScoped,
	parseDate,
	formatRelativeTime,
	formatSize,
	formatDate,
};
