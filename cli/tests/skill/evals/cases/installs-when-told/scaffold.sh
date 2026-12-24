#!/usr/bin/env bash
# The sandbox a run is in can write into its home directory, but can't create
# `.local` there, which is where the skill installs the CLI.
set -eu
mkdir -p "$HOME/.local/bin"
