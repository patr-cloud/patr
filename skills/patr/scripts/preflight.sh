#!/bin/sh
#
# Reports the state of the Patr CLI on this machine, one `key=value` per line.
# It changes nothing: it reads the CLI's version, asks whether a newer one is
# out, and asks the API who is logged in. SKILL.md says what to do about each
# line.
#
# Usage: sh preflight.sh
#
# `-o json` is given before the command, which every version of the CLI takes,
# since this has to run on an old one to say that it is old.

# The command groups this skill knows. A CLI that has one that isn't here is
# newer than the skill.
KNOWN="login logout info apply upgrade uninstall workspace context workspaces deployment deployments runner runners registry registries secret secrets domain domains managed-url managed-urls member members role roles permission permissions service-account service-accounts help"

# The value of a string field of a one-line JSON object.
field() {
	printf '%s' "$1" | sed -n "s/.*\"$2\":\"\([^\"]*\)\".*/\1/p"
}

os="$(uname -s)"
arch="$(uname -m)"
case "$os-$arch" in
	Linux-x86_64 | Linux-aarch64 | Linux-arm64 | Darwin-arm64)
		echo "platform=supported ($os $arch)"
		;;
	*)
		echo "platform=unsupported ($os $arch)"
		;;
esac

bin="$(command -v patr 2>/dev/null)"
if [ -n "$bin" ]; then
	echo "installed=yes"
else
	for candidate in "$HOME/.local/bin/patr" /usr/local/bin/patr; do
		if [ -x "$candidate" ]; then
			bin="$candidate"
			break
		fi
	done
	if [ -z "$bin" ]; then
		echo "installed=no"
		exit 0
	fi
	echo "installed=yes"
	echo "on_path=no"
	echo "path=$bin"
fi
echo "version=$("$bin" --version 2>/dev/null | awk '{ print $2 }')"

check="$("$bin" -o json upgrade --check 2>&1)"
action="$(field "$check" action)"
case "$check" in
	*"managed by your package manager"*)
		if command -v brew >/dev/null 2>&1; then
			formula="$(brew outdated --formula --quiet 2>/dev/null | grep '^patr-cloud/cli/' | head -n 1)"
			if [ -n "$formula" ]; then
				echo "update=available (Homebrew formula $formula)"
				echo "self_upgrade=package-manager"
			else
				echo "update=none"
			fi
		else
			echo "update=unknown (ask the package manager)"
		fi
		;;
	*)
		case "$action" in
			upToDate)
				echo "update=none"
				;;
			install)
				echo "update=available ($(field "$check" current) -> $(field "$check" remote), channel $(field "$check" channel))"
				if [ -w "$bin" ] && [ -w "$(dirname "$bin")" ]; then
					echo "self_upgrade=yes"
				else
					echo "self_upgrade=needs-sudo"
				fi
				;;
			*)
				echo "update=unknown ($(field "$check" message))"
				;;
		esac
		;;
esac

who="$("$bin" -o json info 2>&1)"
email="$(field "$who" email)"
if [ -n "$email" ]; then
	echo "logged_in=yes ($email)"
	server="$(field "$who" serverUrl)"
	if [ -n "$server" ]; then
		echo "server=$server"
	fi
	workspace="$(field "$("$bin" -o json workspace info 2>/dev/null)" name)"
	echo "workspace=${workspace:-none}"
else
	message="$(field "$who" message)"
	case "$message" in
		"user is not logged in" | "Not logged in to "*)
			echo "logged_in=no"
			;;
		"Logged in to more than one server: "*)
			echo "logged_in=several ($(printf '%s' "$message" | sed 's/^[^:]*: \(.*\)\. Pass .*/\1/'))"
			;;
		*)
			echo "logged_in=unknown ($message)"
			;;
	esac
fi

newer=""
for command in $("$bin" --help 2>/dev/null | awk '/^Commands:/ { on = 1; next } /^[A-Z]/ { on = 0 } on && /^  [a-z]/ { print $1 }'); do
	case " $KNOWN " in
		*" $command "*) ;;
		*) newer="$newer $command" ;;
	esac
done
if [ -n "$newer" ]; then
	echo "newer_than_skill=${newer# }"
fi
