import { createEffect, createUniqueId, onCleanup } from "solid-js";
import Alert from "~/components/alert";
import Collapse from "~/components/motion/collapse";

interface FieldErrorProps {
	/** What's wrong with the field. Nothing shows while it's empty. */
	message?: string | null;
	/** The `id` of the input it's about, so screen readers read the error along with it. */
	for?: string;
}

/**
 * The error under a form field. It slides open, so the form doesn't jump. It
 * brings its own spacing: a `gap` on the parent would still appear all at once,
 * so keep it in the same element as its input.
 */
const FieldError = (props: FieldErrorProps) => {
	const errorId = createUniqueId();

	createEffect(() => {
		const input = props.for && props.message ? document.getElementById(props.for) : null;
		if (!input) return;
		input.setAttribute("aria-invalid", "true");
		input.setAttribute("aria-describedby", errorId);
		onCleanup(() => {
			input.removeAttribute("aria-invalid");
			input.removeAttribute("aria-describedby");
		});
	});

	return (
		<Collapse when={!!props.message}>
			<div id={errorId} role="alert" class="pt-1">
				<Alert message={props.message ?? ""} type="error" />
			</div>
		</Collapse>
	);
};

export default FieldError;
