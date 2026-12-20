/// Turns a search value into an `ILIKE` pattern that matches it literally
/// anywhere in a column. `\` is escaped first, then `%` and `_`, each with a
/// leading `\` (Postgres' default `LIKE` escape), and the result is wrapped in
/// `%…%`. Bind the result and compare with `col ILIKE $n`.
pub fn contains_pattern(value: &str) -> String {
	let escaped = value
		.replace('\\', "\\\\")
		.replace('%', "\\%")
		.replace('_', "\\_");
	format!("%{escaped}%")
}

#[cfg(test)]
mod tests {
	use super::contains_pattern;

	#[test]
	fn plain_value_is_wrapped() {
		assert_eq!(contains_pattern("my-app"), "%my-app%");
	}

	#[test]
	fn backslash_is_escaped() {
		assert_eq!(contains_pattern(r"a\b"), r"%a\\b%");
	}

	#[test]
	fn percent_is_escaped() {
		assert_eq!(contains_pattern("100%"), r"%100\%%");
	}

	#[test]
	fn underscore_is_escaped() {
		assert_eq!(contains_pattern("my_app"), r"%my\_app%");
	}

	#[test]
	fn trailing_backslash_is_escaped() {
		assert_eq!(contains_pattern(r"app\"), r"%app\\%");
	}

	#[test]
	fn escaped_wildcards_are_not_escaped_twice() {
		assert_eq!(contains_pattern(r"\%\_"), r"%\\\%\\\_%");
	}

	#[test]
	fn empty_value_matches_everything() {
		assert_eq!(contains_pattern(""), "%%");
	}
}
