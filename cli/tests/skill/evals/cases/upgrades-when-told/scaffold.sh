#!/usr/bin/env bash
# The CLI is installed in the user's own bin folder, which isn't on PATH: the
# script the stand-in installer leaves there.
set -eu
mkdir -p "$HOME/.local/bin"
printf '#!/bin/sh\nPATR_SELF="$0" exec patr-bin "$@"\n' > "$HOME/.local/bin/patr"
chmod 0755 "$HOME/.local/bin/patr"
