//! The skill in `skills/patr`, which tells an agent how to run the CLI.
//!
//! Nothing here runs a model. These hold what the skill says against the CLI
//! as it is built, so a command that is renamed or a flag that is dropped
//! fails here until the skill says the new one.

use std::{
	collections::BTreeSet,
	fs,
	path::{Path, PathBuf},
};

use clap::{CommandFactory, Parser, error::ErrorKind};
use cli::prelude::*;

/// Where the skill is.
fn skill_dir() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../skills/patr")
}

/// Every Markdown file of the skill, with its path from the skill's folder.
fn documents() -> Vec<(String, String)> {
	let mut files = vec![skill_dir().join("SKILL.md")];
	files.extend(
		fs::read_dir(skill_dir().join("references"))
			.expect("the skill has no references")
			.map(|entry| entry.unwrap().path())
			.filter(|path| path.extension().is_some_and(|extension| extension == "md")),
	);
	files.sort();

	files
		.into_iter()
		.map(|path| {
			(
				path.strip_prefix(skill_dir())
					.unwrap()
					.display()
					.to_string(),
				fs::read_to_string(&path).unwrap(),
			)
		})
		.collect()
}

/// Everything a document shows as code: each line of its code blocks, and each
/// piece of inline code, with a line break in one read as a space.
fn code(text: &str) -> Vec<String> {
	let mut code = Vec::new();
	let mut prose = String::new();
	let mut in_block = false;

	for line in text.lines() {
		if line.trim_start().starts_with("```") {
			in_block = !in_block;
		} else if in_block {
			code.push(line.trim().to_string());
		} else {
			prose.push_str(line);
			prose.push('\n');
		}
	}

	code.extend(
		prose
			.split('`')
			.skip(1)
			.step_by(2)
			.map(|span| span.split_whitespace().collect::<Vec<_>>().join(" ")),
	);

	code
}

/// The arguments of a line of shell, without what a shell would do with them:
/// quotes group words and are dropped, and nothing is expanded.
fn words(line: &str) -> Vec<String> {
	let mut words = Vec::new();
	let mut word = String::new();
	let mut quote = None;
	let mut started = false;

	for character in line.chars() {
		match quote {
			Some(open) if character == open => quote = None,
			Some(_) => word.push(character),
			None if character == '"' || character == '\'' => {
				quote = Some(character);
				started = true;
			}
			None if character.is_whitespace() => {
				if started {
					words.push(std::mem::take(&mut word));
					started = false;
				}
			}
			None => {
				word.push(character);
				started = true;
			}
		}
	}
	if started {
		words.push(word);
	}

	words
}

/// The `patr` command a piece of code runs, as its arguments: without the
/// variables set before it, and without what follows it on the line (a pipe, a
/// redirect, another command or a comment). `None` when it isn't one.
fn patr_command(code: &str) -> Option<Vec<String>> {
	let words = words(code);
	let start = words.iter().position(|word| {
		!word
			.split_once('=')
			.is_some_and(|(name, _)| name.chars().all(|c| c.is_ascii_uppercase() || c == '_'))
	})?;

	if words[start] != "patr" || words.len() == start + 1 {
		return None;
	}

	Some(
		words[start..]
			.iter()
			.take_while(|word| !["|", ">", ">>", "&&", ";", "#"].contains(&word.as_str()))
			.cloned()
			.collect(),
	)
}

/// Each command in `SKILL.md` and the references is one the CLI takes: the
/// subcommand exists, and so does every flag, with a value it accepts.
#[test]
fn every_command_it_shows_parses() {
	let mut checked = 0;
	let mut refused = Vec::new();

	for (file, text) in documents() {
		for command in code(&text).iter().filter_map(|code| patr_command(code)) {
			checked += 1;
			match AppArgs::try_parse_from(&command) {
				Ok(_) => {}
				Err(error)
					if matches!(
						error.kind(),
						ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
					) => {}
				Err(error) => refused.push(format!(
					"{file}: `{}`\n{}",
					command.join(" "),
					error.render()
				)),
			}
		}
	}

	assert!(
		refused.is_empty(),
		"the skill shows commands the CLI doesn't take:\n\n{}",
		refused.join("\n")
	);
	assert!(checked > 50, "only found {checked} commands in the skill");
}

/// `preflight.sh` lists the command groups the skill knows, to tell a CLI that
/// is newer than the skill. A group added to the CLI has to be added there, and
/// to the skill.
#[test]
fn preflight_knows_every_command_group() {
	let script = fs::read_to_string(skill_dir().join("scripts/preflight.sh")).unwrap();
	let known = script
		.lines()
		.find_map(|line| line.strip_prefix("KNOWN=\""))
		.expect("preflight.sh has no KNOWN line")
		.trim_end_matches('"')
		.split(' ')
		.map(str::to_string)
		.collect::<BTreeSet<_>>();

	let groups = AppArgs::command()
		.get_subcommands()
		.map(|command| command.get_name().to_string())
		.chain(["help".to_string()])
		.collect::<BTreeSet<_>>();

	assert_eq!(
		known, groups,
		"`KNOWN` in skills/patr/scripts/preflight.sh isn't the CLI's command groups. Update it, \
		 and say what the new group does in skills/patr/SKILL.md."
	);
}
