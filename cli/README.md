# Patr CLI

`patr` is the command-line tool for managing your Patr resources — deployments, runners, container registry, and more — from your terminal.

## Install

One-liner:

```sh
curl -fsSL https://raw.githubusercontent.com/patr-cloud/patr/develop/assets/cli/install.sh | sh
```

Installs to `/usr/local/bin/patr` (prompts for your password). Supports Linux x86_64 / arm64 and macOS arm64.

### Options

Pick a release channel (default: `alpha`):

```sh
curl -fsSL https://raw.githubusercontent.com/patr-cloud/patr/develop/assets/cli/install.sh | sh -s -- --channel beta
```

Install to a user-owned directory (no sudo):

```sh
curl -fsSL https://raw.githubusercontent.com/patr-cloud/patr/develop/assets/cli/install.sh | sh -s -- --prefix $HOME/.local/bin
```

The script refuses to overwrite an existing install — use `patr upgrade` to update or `patr uninstall` to reinstall from scratch.

## Keeping it up to date

```sh
patr upgrade
```

Tracks the channel you installed on. Switch channels with `patr upgrade --channel stable|beta|alpha`; the choice is persisted. Use `--check` to see what would happen without modifying anything.

## Uninstall

```sh
patr uninstall
```

Removes the CLI config, the runner config and database, any installed systemd runner services, and the binary itself. Pass `--purge` to also tear down resources managed by Patr runners on this host (`docker swarm leave --force`).

## Use it from a coding agent

[`skills/patr`](../skills/patr) is a skill that teaches an AI coding agent to drive the CLI. With it, you ask for what you want ("deploy this to Patr and give me a URL") and the agent runs the commands. It also installs the CLI if it's missing, walks you through creating an API token and logging in, and tells you when the CLI is out of date. Both ways of installing it download only that folder, not this repository.

### Claude Code

```
/plugin marketplace add https://raw.githubusercontent.com/patr-cloud/patr/develop/.claude-plugin/marketplace.json
/plugin install patr@patr-cloud
```

To get new versions as they land, turn on auto-update for the marketplace: `/plugin`, then **Marketplaces**, then `patr-cloud`. Without it, update by hand with `/plugin marketplace update patr-cloud`.

### Codex, Cursor, Gemini CLI, OpenCode, GitHub Copilot and others

The skill is in the open [Agent Skills](https://agentskills.io) format, which most agents read. [`skills`](https://github.com/vercel-labs/skills) installs it for the agents it finds on your machine:

```sh
npx skills add https://github.com/patr-cloud/patr/tree/develop/skills/patr
```

Add `-g` to install it for every project and not only the current one. `npx skills update` fetches the latest version.

Without Node, copy the `skills/patr` folder into your agent's skills folder.

### Using it

Ask for anything to do with Patr and the agent picks the skill up by itself. To call it by name, it's `/patr` in Claude Code.

## Getting started

```sh
patr login             # authenticate with your Patr account
patr info              # show the current user
patr deployments       # list deployments in the current workspace
patr --help            # full command reference
```
