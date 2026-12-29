# Runners

A runner is the `patr` CLI itself, running as a long-lived process on a machine with Docker. It
connects out to Patr, and starts, stops and routes to the containers of every deployment assigned
to it. Flags that aren't spelled out here are in each command's `--help`.

## See what there is

```sh
patr runners
patr runner info builder
patr runner logs builder -n 100
patr runner deployments --runner builder
```

A runner that shows as disconnected runs nothing new, and its deployments report `unreachable`.
The usual reasons are that its machine is off or asleep, that the runner process isn't running
on it, or that Docker isn't.

## Set one up on this machine

Before any of it, tell the user what it does to the machine, and get a yes:

- It needs Docker installed and running here, and puts Docker into swarm mode.
- The machine serves the deployments for as long as the runner runs. A laptop that sleeps takes
  them down with it, so a runner belongs on a machine that stays on.
- It listens for web traffic on ports 80 and 443 unless told otherwise.

Then:

```sh
patr runner setup new builder --runner-exposure-type private
patr runner service install --start
patr runner wait builder --for connected --timeout 120
```

- `setup new` creates the runner in the workspace and writes its config on this machine. It needs
  a login. `--runner-exposure-type` is how the deployments are reached, and has no default, so
  ask the user:
  - `private`: through a tunnel that Patr runs. Nothing has to be opened on the machine, so this
    is the one for a machine behind a home or office router. Only Patr's cloud has the tunnel: a
    self-hosted Patr refuses `private`.
  - `public-ip`: at the machine's own public addresses, given with `--ip-address`.
  - `public-dns`: at a DNS name that points at the machine, given with `--dns-name`.
- `service install` makes it a systemd service, so it survives a restart of the machine. It is
  for Linux with systemd, and it runs `sudo`: when that would ask for a password, have the user
  run the command in their own terminal.
- Where there is no systemd (macOS), the runner is `patr runner run`, which stays in the
  foreground until it is stopped. Have the user start it in a terminal of their own that they
  keep open. Don't start it from your shell, where it would block and then die with your session.
- `patr runner current` shows the runner this machine is set up as, and
  `patr runner service status` whether its service is up.

## Move a runner to another machine, or repair one

`patr runner setup reconnect builder` sets this machine up as a runner that already exists. It
makes a new token for the runner, which cuts off the machine that was using the old one, so it
asks for `-y`: say that to the user first.

A machine that isn't logged in can do the same with the runner's own token, given as
`--runner-token` or `PATR_RUNNER_TOKEN`, along with the runner's ID and `-w <workspace ID>`. For
a runner of a self-hosted Patr, add `--server` with its address, on this command and on
`patr runner current` and `patr runner deployments` after it. The runner itself reads the
address from its config. The runner's token is sent to that address, so it has to be the one
the user gave (see "A self-hosted Patr" in `SKILL.md`).

If the machine is already set up as a different runner, the command refuses without `--force`.
Replacing it makes the new runner remove the old one's containers and volumes from the machine.
Only do that when the user asks for it in those terms.

## After upgrading the CLI

`patr upgrade` replaces the program, and a runner that is already running keeps the old one in
memory. Restart it to pick the new one up: `sudo systemctl restart patr-docker-runner` for the
service, or stop and start `patr runner run`.

## Remove one

```sh
patr runner service uninstall
patr runner delete builder -y
```

A runner that still has deployments can't be deleted, and the command fails with `resourceInUse`.
List them with `patr runner deployments --runner builder`, and move them to another runner or
delete them first, each with the user's say.
