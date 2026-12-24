#!/bin/sh
#
# Runs the skill's eval cases on one model, in real Claude Code sessions.
#
#   cli/tests/skill/evals/run.sh <model> [options of `claude plugin eval`]
#
# `<model>` is `fable`, `sonnet`, `haiku` or a full model name. The runs are
# billed like any other session, and are only ever started by hand.
#
# `claude plugin eval` reads the cases of a plugin from a folder inside it, and
# the cases aren't shipped with the skill. So this stages a copy of the skill
# with the cases in it under `target/skill-evals`, beside the stand-ins that a
# run finds in place of `patr`, `curl`, `sudo` and `brew`. A run is sandboxed:
# it has a home directory of its own and no network, so nothing it does
# reaches a real machine or account. The stand-in `patr` has the real CLI check
# its arguments, which is why this builds the CLI first.
#
# A case's tag says which stand-ins it runs with: `cli` has the CLI installed,
# and `no-cli` doesn't. The sandbox only runs programs from the folders on
# PATH, so the stand-in CLI is on it in both, as `patr-bin`, and `patr` is a
# script that runs it.

set -eu

model="${1:?usage: run.sh <model> [options of claude plugin eval]}"
shift

here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../../../.." && pwd)"
stage="$repo/target/skill-evals"
claude="$(command -v claude)"

SQLX_OFFLINE=true cargo build --package cli --manifest-path "$repo/Cargo.toml"

rm -rf "$stage/patr" "$stage/stubs" "$stage/stubs-cli"
mkdir -p "$stage/patr"
cp -R "$repo/skills/patr/." "$stage/patr/"
cp -R "$here/cases" "$stage/patr/evals"
cp -R "$here/stubs" "$here/stubs-cli" "$stage/"
cp "$repo/target/debug/patr" "$stage/stubs/patr-real"

# On macOS, `/usr/bin/python3` goes through `xcrun`, which can't write its cache
# in the sandbox and says so in the output of every command, and the sandbox
# won't run an interpreter from a home directory. So the stand-in runs on the
# system's own interpreter, by its path.
python="$(xcrun --find python3 2>/dev/null || command -v python3)"
sed -i.bak "1s|.*|#!$python|" "$stage/stubs/patr-bin"
rm "$stage/stubs/patr-bin.bak"

status=0
for group in cli no-cli; do
	path="$stage/stubs:/usr/bin:/bin:/usr/sbin:/sbin"
	if [ "$group" = cli ]; then
		path="$stage/stubs-cli:$path"
	fi

	PATH="$path" "$claude" plugin eval "$stage/patr" \
		--model "$model" \
		--tag "$group" \
		--allow-tools Bash \
		--scaffold \
		--trust-plugin \
		--no-publish \
		--output-dir "$stage/results/$model/$group" \
		--report "$stage/results/$model/$group/report.html" \
		--json "$stage/results/$model/$group/result.json" \
		"$@" || status=$?
done

echo "Results are in $stage/results/$model"
exit "$status"
