# Self-hosted Patr

Run your own Patr instance on a Linux server. In the commands below, replace `patr.example.com` with your domain.

## What you need

- A Linux server with [Docker](https://docs.docker.com/engine/install/) and Compose v2. Idle, Patr used under 400 MB of memory in our tests.
- A public domain that already points to the server. Do this first: Let's Encrypt, which issues the certificate, will limit failed attempts.
- Ports 80 and 443, free on the server and open to the internet.
- An SMTP server, if anyone else will join. You can [set it up later](#set-up-smtp-later).

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/patr-cloud/patr/develop/assets/self-hosted/install.sh | sh
```

It asks for:

- the domain
- the SMTP details (press Enter at the host to skip them)
- a name for your workspace
- your name, email address and password. The email address can't be changed later.

It installs into `./patr`. To use another directory:

```sh
curl -fsSL https://raw.githubusercontent.com/patr-cloud/patr/develop/assets/self-hosted/install.sh | sh -s -- --dir /opt/patr
```

To install without being asked anything, set the answers as environment variables. Replace `--dir /opt/patr` with `--help` to list them.

## After it finishes

1. Log in at `https://patr.example.com`.
2. Add a runner at `https://patr.example.com/runners/new`, which gives you the commands. The runner is what runs your deployments. It needs another Linux machine with Docker, because Patr uses ports 80 and 443 of this one.
3. To use the CLI, [install it](../../cli/README.md#install) and log in. It opens the dashboard for you to create an API token.

   ```sh
   patr login --server https://patr.example.com
   ```

4. To push images to Patr's registry, log in with an API token as the password:

   ```sh
   docker login patr.example.com -u patr
   ```

## Upgrade

**Don't upgrade on your own yet. [Open an issue](https://github.com/patr-cloud/patr/issues/new) and we'll take you through it.**

Patr is still changing a lot, and a new version can break an instance in ways the installer can't fix for you. Until that settles, we help with every upgrade by hand.

## Files and backups

Everything is in the install directory: the settings and keys in `.env`, and the data in `data/`.

**Don't lose `.env` or change a key in it.** Without the same keys, no password works and no secret can be read.

Back these up together:

| What            | What it holds                     |
| --------------- | --------------------------------- |
| `.env`          | Settings and keys                 |
| `data/postgres` | Accounts, workspaces, deployments |
| `data/s3`       | Registry images, logs, metrics    |
| `data/secrets`  | Secrets                           |

Stop Patr while you copy them, and copy as root, since the folders in `data/` aren't yours. From the install directory, `docker compose stop` stops it and `docker compose up -d` starts it again.

The rest of `data/` is `logs` and `metrics` (the most recent logs and metrics) and `caddy` (the certificate).

Watch the disk: logs are kept for 30 days and metrics for 90, and each upgrade leaves the old images behind until you run `docker image prune`.

## Set up SMTP later

Without SMTP, nobody else can join and passwords can't be reset by email.

1. Change these lines in `.env`:

   ```sh
   PATR_SMTP_HOST="smtp.example.com"
   PATR_SMTP_PORT=587
   PATR_SMTP_SECURE=false
   PATR_SMTP_USERNAME="username"
   PATR_SMTP_PASSWORD="password"
   PATR_SMTP_FROM="patr@example.com"
   ```

   - Set `PATR_SMTP_SECURE` to `true` for port 465 (TLS), and `false` for any other port (STARTTLS).
   - Keep the double quotes. Inside them, put a backslash before every `\`, `"` and `$`.

2. From the install directory, run `docker compose up -d`. It restarts Patr with the new settings.

## Reset a password without SMTP

From the install directory, run this, then type the new password and press Enter. Nothing shows as you type.

```sh
stty -echo; head -n 1 | docker compose exec -T api ./api reset-password --email you@example.com; stty echo
```

This also logs that user out everywhere.
