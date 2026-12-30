# When something fails

Find the message or the symptom, and do what is next to it. When the message itself says what to
do, do that.

## What the CLI says

| It says | What it means | Do this |
| --- | --- | --- |
| `Missing a required input` and a list of flags | You have no terminal, so it couldn't ask. | Run it again with those flags. For `--token` on `patr login`, see "Log in" in `SKILL.md`. For `--workspace`, `patr workspaces`, ask which, then `patr workspace switch acme`. |
| `This needs to be confirmed. Pass -y …` | It deletes or replaces something. | Tell the user what, and add `-y` only on their say. |
| `Not logged in to` a server | There is no login for the server the command talks to, which the message names. `Logged in to:` after it lists the servers there is one for. | "Log in" in `SKILL.md`. When the user meant a server on that list, see "A self-hosted Patr" there. |
| `Logged in to more than one server` | There is a login for each server it names, and nothing says which one the command is for. | Ask the user which one, and pass it with `--server` on every command: "A self-hosted Patr" in `SKILL.md`. |
| `error loading CLI state` | The file the logins are saved in can't be read, so the CLI can't tell which server a command is for and stops. | Show the user the message. Logging in again writes a new file: `patr login --server app.patr.cloud` for Patr's cloud, or with the self-hosted address they gave. |
| `user is not in any workspace` | The account is in none, so there is nothing to pick from. | They join or create one at <https://app.patr.cloud>, which shows the invites waiting for them, then switch it on for their token: see "The token can't do it" below. |
| `unrecognized subcommand` or `unexpected argument` | The installed CLI doesn't have it: it is older than this skill, or the flag was guessed. | Check the command's `--help`. If it isn't there, "Upgrade" in `SKILL.md`. |
| `no … named …` | Nothing in this workspace has that name. | List that kind of thing. It may be in another workspace: `-w`. |
| A name that matches several | Names aren't unique. | Use the ID from the list command. |
| `nothing to update` | An `update` with no flag that changes anything. | Give the flags for the change. |
| `unauthorized: You are not authorized to perform that action` | The token isn't allowed to do that here. | See "The token can't do it" below. |
| `Your access token has expired`, or the token is refused as not valid | The saved login no longer works. | "Log in" in `SKILL.md`, with a new token. |
| `resourceDoesNotExist` for something the user says is there | It is in another workspace, or the token can't see it. | Check the workspace, then "The token can't do it" below. |
| `resourceInUse` | Something else still depends on it. | Remove or move what depends on it first, such as the deployments on a runner. |
| `internalServerError` with a message about a connection | The request never arrived. | Check the network and try again. |
| `internalServerError` with `error decoding response body` | The CLI is older than the server and can't read its answer. | "Upgrade" in `SKILL.md`, then the command again. |

## The token can't do it

An API token only reaches the workspaces that are switched on for it, with the permissions picked
for each, and never more than its owner has. One its owner joined or created after making the token
isn't switched on, even though `patr workspaces` lists it. When a command is refused:

1. `patr info` says whose login this is, and `patr workspace info` which workspace it is aimed at.
   A wrong workspace is the most common cause: `patr workspaces`, then `-w` or
   `patr workspace switch acme`.
2. If the workspace is right, the token lacks the permission. The user opens the token at
   <https://app.patr.cloud/profile/api-tokens>, switches that workspace on with the access it
   needs, and saves it. The login they have keeps working.
3. If the user themselves lacks it, someone who administers the workspace has to grant them a
   role (`references/access.md`).

A token is never changed from the CLI, and the dashboard is the only place to make or delete one.

## A deployment isn't up

`patr deployment info api` gives its status, and `references/deploy.md` says what each one means.
The quick ones:

- `unreachable`: its runner is disconnected. `patr runners`, then `references/runners.md`.
- `crashing`: `patr deployment logs api -n 200`. Usually a missing variable, or a program that
  exits when it should keep running.
- `image_pull_failed`: the image name or tag is wrong, or the tag was never pushed.
  `patr registry tags api` lists what Patr's registry has.
- `invalid_architecture`: built for another processor. Build again with `--platform`.
- `running`, but the URL doesn't answer: the program listens on `127.0.0.1` in place of
  `0.0.0.0`, or on another port than the one the deployment exposes.

## A push didn't deploy

- `--deploy-on-push` is off: `patr deployment update api --deploy-on-push`.
- The push went to another tag than the one the deployment runs. `patr deployment info api` shows
  the tag.
- The runner is disconnected, so nothing picked it up.

## A domain or a managed URL isn't working

- `patr domain verify example.com` fails until the TXT record that `patr domain info example.com`
  prints is visible to the world. A new record can take minutes to hours. Don't loop on it: tell
  the user and check again later.
- `patr managed-url verify app.example.com` fails until the hostname has the CNAME record that
  the dashboard shows for it.

## Building or pushing an image

- `Not logged in to` the registry, which is `registry.patr.cloud` or a self-hosted Patr's own
  address: run `patr registry login`, then the command again.
- `docker` isn't found or can't connect: Docker has to be installed and running on this machine
  for `registry build`, `registry push` and `registry login`. That is for the user to start.
- On macOS, `registry login` can fail on a keychain entry that already exists. Run
  `docker logout registry.patr.cloud`, or `docker logout` with a self-hosted Patr's own address,
  then log in again.

## The CLI itself

- `patr: command not found` right after installing: its folder isn't on `PATH`. Use the full
  path, such as `"$HOME/.local/bin/patr"`.
- `patr upgrade` asks for a password or fails on permissions: the CLI is in a folder that needs
  `sudo`. The user runs it in their own terminal.
- `self-update is disabled for this build`: a package manager installed it, so upgrade it there.
- The same error twice with nothing changed: stop and show the user the exact message. Don't
  work around the CLI by calling Patr's API directly.
