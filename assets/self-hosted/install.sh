#!/bin/sh
#
# Patr self-hosted installer. Sets up a Patr instance on this server, or
# upgrades the one that is already there.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/patr-cloud/patr/develop/assets/self-hosted/install.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/patr-cloud/patr/develop/assets/self-hosted/install.sh | sh -s -- --dir /opt/patr

set -eu

REPO="patr-cloud/patr"
LINE_BREAK="
"
TMP=""
ECHO_OFF=""

usage() {
	cat <<EOF >&2
Patr self-hosted installer

Usage:
  install.sh [--dir <dir>] [--channel stable|beta|alpha]

Options:
  --dir <dir>        Directory to keep the instance's files in. Default: ./patr
  --channel <name>   Release channel to install (default: alpha until stable is ready).
  -h, --help         Show this help.

Run it again with the same --dir to upgrade.

To install without being asked anything, set these in the environment:
  PATR_DOMAIN, PATR_WORKSPACE_NAME, PATR_ADMIN_FIRST_NAME, PATR_ADMIN_LAST_NAME,
  PATR_ADMIN_EMAIL, PATR_ADMIN_PASSWORD, PATR_SMTP_HOST (empty to skip SMTP),
  PATR_SMTP_PORT, PATR_SMTP_USERNAME, PATR_SMTP_PASSWORD, PATR_SMTP_FROM
EOF
}

fail() {
	echo "error: $1" >&2
	exit 1
}

require() {
	command -v "$1" >/dev/null 2>&1 || fail "required command not found on PATH: $1"
}

cleanup() {
	[ -z "$TMP" ] || rm -rf "$TMP"
	[ -z "$ECHO_OFF" ] || stty echo </dev/tty
}

# Asks for the variable $1 with the prompt $2, unless the environment has it.
# $3 is `optional` if the answer may be empty, and `hidden` if it's a password.
ask() {
	eval "answer=\"\${$1-}\" is_set=\"\${$1+set}\""
	if [ -z "$answer" ] && { [ -z "$is_set" ] || [ "${3-}" != optional ]; }; then
		(: </dev/tty) 2>/dev/null || fail "$1 is missing, and there is no terminal to ask for it on"
		if [ "${3-}" = hidden ]; then
			ECHO_OFF=1
			stty -echo </dev/tty
		fi
		while [ -z "$answer" ]; do
			printf '%s: ' "$2" >/dev/tty
			IFS= read -r answer </dev/tty || fail "no answer for $1"
			[ -z "$ECHO_OFF" ] || echo >/dev/tty
			[ "${3-}" != optional ] || break
		done
		if [ -n "$ECHO_OFF" ]; then
			stty echo </dev/tty
			ECHO_OFF=""
		fi
	fi
	case "$answer" in
		*"$LINE_BREAK"*) fail "$1 can't have a line break in it" ;;
	esac
	eval "$1=\$answer"
}

ask_domain() {
	ask PATR_DOMAIN "Domain that points to this server (for example patr.example.com)"
	domain="$(printf '%s' "$PATR_DOMAIN" | tr '[:upper:]' '[:lower:]')"
	domain="${domain#https://}"
	domain="${domain#http://}"
	domain="${domain%/}"
	domain="${domain%:443}"
	case "$domain" in
		# A port is only for trying Patr out on localhost.
		localhost:*[!0-9]* | localhost:) fail "'$PATR_DOMAIN' isn't a domain like patr.example.com" ;;
		localhost:*) ;;
		"" | -* | .* | *[!a-z0-9.-]*) fail "'$PATR_DOMAIN' isn't a domain like patr.example.com" ;;
	esac
}

ask_smtp() {
	ask PATR_SMTP_HOST "SMTP host (or press Enter to skip, but nobody else can join without one)" optional
	if [ -z "$PATR_SMTP_HOST" ]; then
		PATR_SMTP_HOST="smtp.invalid"
		PATR_SMTP_PORT="587"
		PATR_SMTP_USERNAME="none"
		PATR_SMTP_PASSWORD="none"
		PATR_SMTP_FROM="no-reply@smtp.invalid"
	fi
	ask PATR_SMTP_PORT "SMTP port (465 or 587)"
	case "$PATR_SMTP_PORT" in
		*[!0-9]*) fail "the SMTP port must be a number" ;;
	esac
	ask PATR_SMTP_USERNAME "SMTP username"
	ask PATR_SMTP_PASSWORD "SMTP password" hidden
	ask PATR_SMTP_FROM "Address to send emails from"
}

ask_admin() {
	ask PATR_WORKSPACE_NAME "Name of your workspace"
	ask PATR_ADMIN_FIRST_NAME "Your first name"
	ask PATR_ADMIN_LAST_NAME "Your last name"
	while [ -z "${PATR_ADMIN_EMAIL-}" ]; do
		ask PATR_ADMIN_EMAIL "Your email address"
		confirmed=""
		ask confirmed "You will log in as $PATR_ADMIN_EMAIL, and it can't be changed later. Is it right? [y/n]"
		case "$confirmed" in
			y | Y | yes) ;;
			*) unset PATR_ADMIN_EMAIL ;;
		esac
	done
	while [ -z "${PATR_ADMIN_PASSWORD-}" ]; do
		ask PATR_ADMIN_PASSWORD "Your password (8+ characters: upper and lower case, a digit, and a symbol like ! or @)" hidden
		password_again=""
		ask password_again "Your password again" hidden
		if [ "$PATR_ADMIN_PASSWORD" != "$password_again" ]; then
			echo "The passwords don't match."
			unset PATR_ADMIN_PASSWORD
		fi
	done
	admin_password="$PATR_ADMIN_PASSWORD"
	unset PATR_ADMIN_PASSWORD
}

# Everything comes from one commit, so that the files fit each other.
download() {
	url="${PATR_FILES_URL-}"
	if [ -z "$url" ]; then
		case "$channel" in
			alpha) branch="develop" ;;
			beta) branch="staging" ;;
			stable) branch="master" ;;
		esac
		commit="$(curl -fsSL -H "Accept: application/vnd.github.sha" "https://api.github.com/repos/$REPO/commits/$branch")" ||
			fail "couldn't get the latest version from GitHub. Try again in a few minutes"
		url="https://raw.githubusercontent.com/$REPO/$commit"
	fi
	for file in \
		assets/self-hosted/docker-compose.yml \
		assets/self-hosted/Caddyfile \
		assets/self-hosted/openbao.hcl \
		config/production/loki.yaml \
		config/production/loki-overrides.yaml \
		config/production/mimir.yaml \
		config/production/mimir-overrides.yaml; do
		curl -fsSL "$url/$file" -o "$TMP/${file##*/}" || fail "couldn't download $url/$file"
	done
	# The containers don't all run as this user. Nothing in these is secret.
	chmod 644 "$TMP"/*
	mv "$TMP"/* .
}

# Prints a line of .env with the value escaped, which `echo` would undo.
setting() {
	printf '%s="%s"\n' "$1" "$(printf '%s' "$2" | sed 's/[\\"$]/\\&/g')"
}

write_env() {
	{
		echo "# The settings and the keys of this Patr instance. Don't lose this file or change"
		echo "# the keys: what Patr has stored can't be read without them."
		echo "PATR_CHANNEL=$channel"
		echo "PATR_DOMAIN=$domain"
		for name in PASSWORD_PEPPER JWT_SECRET POSTGRES_PASSWORD S3_SECRET OPENBAO_SEAL_KEY OPENBAO_TOKEN; do
			secret="$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')"
			[ "${#secret}" -eq 64 ] || fail "couldn't generate a key from /dev/urandom"
			echo "PATR_$name=$secret"
		done
		setting PATR_SMTP_HOST "$PATR_SMTP_HOST"
		echo "PATR_SMTP_PORT=$PATR_SMTP_PORT"
		echo "# true for TLS (port 465), false for STARTTLS"
		if [ "$PATR_SMTP_PORT" -eq 465 ]; then
			echo "PATR_SMTP_SECURE=true"
		else
			echo "PATR_SMTP_SECURE=false"
		fi
		setting PATR_SMTP_USERNAME "$PATR_SMTP_USERNAME"
		setting PATR_SMTP_PASSWORD "$PATR_SMTP_PASSWORD"
		setting PATR_SMTP_FROM "$PATR_SMTP_FROM"
	} >"$TMP/.env"
	mv "$TMP/.env" .env
}

create_admin() {
	docker compose up -d --wait postgres redis </dev/null
	status=0
	printf '%s\n' "$admin_password" |
		docker compose run --rm -T --no-deps api ./api create-admin \
			--email="$PATR_ADMIN_EMAIL" \
			--first-name="$PATR_ADMIN_FIRST_NAME" \
			--last-name="$PATR_ADMIN_LAST_NAME" \
			--workspace-name="$PATR_WORKSPACE_NAME" || status=$?
	# 3 means that there is a workspace already.
	case "$status" in
		0 | 3) : >.admin-created ;;
		*) fail "couldn't create your account. Run this script again to change your answers" ;;
	esac
}

answers() {
	port=443
	insecure=""
	case "$domain" in
		*:*) port="${domain#*:}" ;;
	esac
	# Caddy signs the certificate for localhost itself.
	case "$domain" in
		localhost | localhost:*) insecure="-k" ;;
	esac
	# Not every network lets a server reach itself on its public address.
	curl -fs -o /dev/null --max-time 10 --noproxy '*' ${insecure:+"$insecure"} \
		--resolve "${domain%%:*}:$port:127.0.0.1" "https://$domain$1"
}

main() {
	dir="./patr"
	channel=""

	while [ $# -gt 0 ]; do
		case "$1" in
			--dir)
				[ $# -ge 2 ] || fail "--dir requires an argument"
				dir="$2"
				shift 2
				;;
			--channel)
				[ $# -ge 2 ] || fail "--channel requires an argument"
				channel="$2"
				shift 2
				;;
			-h | --help)
				usage
				exit 0
				;;
			*)
				echo "error: unknown argument: $1" >&2
				usage
				exit 1
				;;
		esac
	done

	case "$channel" in
		"" | stable | beta | alpha) ;;
		*) fail "--channel must be one of: stable, beta, alpha (got '$channel')" ;;
	esac

	require curl
	require docker
	docker compose version >/dev/null 2>&1 || fail "Docker Compose v2 is missing: https://docs.docker.com/compose/install/linux/"
	docker info >/dev/null 2>&1 || fail "can't reach Docker. Is it running, and can this user use it?"

	umask 077
	mkdir -p "$dir"
	cd "$dir"
	dir="$(pwd)"

	installed=""
	if [ -f .env ]; then
		installed=1
		current="$(sed -n 's/^PATR_CHANNEL=//p' .env)"
		[ "${channel:-$current}" = "$current" ] ||
			fail "this instance is on the $current channel. To move it, change PATR_CHANNEL in $dir/.env and run this script again"
		channel="$current"
	else
		[ ! -e docker-compose.yml ] ||
			fail "$dir has a docker-compose.yml that isn't a Patr instance's. Use another --dir"
		[ ! -e data ] ||
			fail "$dir has the data of a Patr instance, but no .env with its keys. Put its .env back, or use another --dir"
		channel="${channel:-alpha}"
		for port in 80 443; do
			status=0
			curl -s -o /dev/null --max-time 3 --noproxy '*' "http://127.0.0.1:$port" || status=$?
			# 7 is curl's code for a connection that was refused.
			[ "$status" -eq 7 ] || fail "port $port is in use on this server, and Patr needs it"
		done
	fi

	chmod 700 .
	trap cleanup EXIT
	trap 'exit 1' INT TERM
	TMP="$(mktemp -d ./.download.XXXXXX)"

	echo "Patr self-hosted installer (channel: $channel, directory: $dir)"
	echo ""

	if [ -z "$installed" ]; then
		ask_domain
		ask_smtp
	fi
	if [ ! -f .admin-created ]; then
		ask_admin
	fi

	echo "Downloading Patr..."
	download
	if [ -z "$installed" ]; then
		write_env
	fi

	# Compose prefers the environment to .env, so nothing in .env may be in both.
	while IFS='=' read -r name _; do
		case "$name" in
			PATR_*) unset "$name" ;;
		esac
	done <.env
	domain="$(sed -n 's/^PATR_DOMAIN=//p' .env)"

	docker compose pull </dev/null
	if [ ! -f .admin-created ]; then
		create_admin
	fi
	# Compose doesn't notice that a file it mounts has changed.
	docker compose up -d ${installed:+--force-recreate} </dev/null

	echo ""
	echo "Waiting for https://$domain..."
	tries=0
	until answers /api/info && answers /login; do
		tries=$((tries + 1))
		[ "$tries" -lt 60 ] ||
			fail "https://$domain isn't answering. Check that the domain points to this server and that ports 80 and 443 are open to the internet. To see the logs: cd $dir && docker compose logs caddy api"
		sleep 5
	done

	cat <<EOF

Patr is running at https://$domain

To run deployments, add a runner: https://$domain/runners/new
It needs another Linux machine with Docker, because Patr uses ports 80 and 443 of this one.

To use the CLI:
    patr login --server https://$domain

Back up $dir. It has Patr's data, and the keys in .env that the data can't be read without.
EOF
	if grep -q '^PATR_SMTP_HOST="smtp.invalid"' .env; then
		cat <<EOF

SMTP isn't set up, so nobody else can join and passwords can't be reset by email.
To set it up: https://github.com/$REPO/blob/develop/assets/self-hosted/README.md#set-up-smtp-later
EOF
	fi
}

main "$@"
