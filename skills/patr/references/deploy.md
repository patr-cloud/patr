# Deploying

How to get an image running on Patr and reachable, and how to change it afterwards. Flags that
aren't spelled out here are in each command's `--help`.

## What a deployment needs

1. **A connected runner.** `patr runners` lists them with whether each is connected. With none
   connected, nothing can run: set one up first (`references/runners.md`).
2. **An image the runner can pull**, from Patr's registry or a public one.
3. **A container that listens on `0.0.0.0`**, on the port the deployment exposes. One that
   listens on `127.0.0.1` starts and can't be reached.

## Run an image that is already published

```sh
patr deployment create web --image docker.io/library/nginx:1.27 --runner builder --port 80:http --wait
```

- `--image` holds the registry, the image and the tag. They can also be given apart, with
  `--registry` and `--tag`.
- `--port` is given once per port, as `PORT:http`.
- It starts as soon as it is created, and `--wait` returns once it is running.
  `--no-deploy-on-create` creates it stopped.
- Variables are `--env KEY=VALUE`, once each, or `--env-file` with a dotenv file.

## Build an image and run it

```sh
patr registry create api
patr registry login
patr registry build . --repository api --tag v1 --push
patr deployment create api --registry registry.patr.cloud --repository api --tag v1 --runner builder --port 8080:http --deploy-on-push --wait
```

- The order matters: the repository, then the image in it, then the deployment, since the first
  start pulls that tag.
- `--registry registry.patr.cloud` is Patr's own registry on Patr's cloud. On a self-hosted Patr,
  give the server's own registry in its place: the first part of what `patr registry url api`
  prints, as in `patr.example.com/<workspace ID>/api`.
- `registry build` runs `docker build` on this machine, so Docker has to be running here. Always
  give `--tag` and `--push`: without a terminal, a build without `--push` is left on this machine.
- When this machine and the runner have different processors (an Apple silicon laptop and an
  x86_64 server), add `--platform linux/amd64`, or whichever the runner is. Otherwise the
  deployment ends up as `invalid_architecture`.
- For an image that is already built, `patr registry push my-app:v1 --repository api --tag v1`.
  `patr registry url api` prints the full path, for a plain `docker push`.
- `--deploy-on-push` runs the new image whenever that same tag is pushed again. That is the
  whole release loop: build and push the tag the deployment runs. A push to another tag deploys
  nothing; `patr deployment update api --tag v2` moves the deployment to it.

## See how it is doing

```sh
patr deployment info api
patr deployment logs api -n 100
```

| Status | What it means |
| --- | --- |
| `deploying` | The runner is pulling the image or starting it. A large image takes a while the first time. |
| `running` | Up. |
| `stopped` | Not meant to run. `patr deployment start api --wait` starts it. |
| `crashing` | The container keeps exiting. Read its logs. |
| `health_check_failing` | A probe set on the deployment isn't answering. |
| `image_pull_failed` | The runner can't pull the image: a wrong name or tag, or a registry it can't reach. |
| `invalid_architecture` | The image has no build for the runner's processor. Rebuild with `--platform`. |
| `errored` | The runner couldn't apply it. `patr runner logs builder` says why. |
| `unreachable` | The runner isn't connected, so nobody knows. See `references/runners.md`. |

To wait for one of several outcomes, name them all, so a failure ends the wait too:

```sh
patr deployment wait api --for running,crashing,image_pull_failed --timeout 300
```

## Reach it

Each port a deployment exposes is served at `https://<port>-<deployment ID>.onpatr.cloud`, with
the ID that `patr deployment info api -o json` gives. It needs no domain and no DNS. Check it with
`curl` before telling the user it works.

For a hostname on the user's own domain:

```sh
patr domain add example.com
patr domain info example.com
patr domain verify example.com
patr managed-url create --sub-domain app --domain example.com --path / --type proxy-deployment --deployment api --port 8080
patr managed-url verify app.example.com
```

- `domain info` prints the TXT record that proves the domain is theirs. The user adds it at their
  DNS provider, which you can't do for them, and `domain verify` passes once it is visible. A
  managed URL can't be created on a domain that isn't verified.
- `--sub-domain @` is the domain itself.
- The hostname then needs a CNAME record that points at Patr. The dashboard's Managed URLs page
  shows which. `managed-url verify` says whether it is in place; a new record can take a while.
- `--type proxy-url --url …` sends requests to another URL, and `--type redirect --url …`
  redirects them.

## Change it

```sh
patr deployment update api --tag v2
patr deployment update api --env LOG_LEVEL=debug --remove-env OLD_FLAG
patr deployment update api --min-horizontal-scale 2 --max-horizontal-scale 4
```

- `update` changes only what its flags name, and keeps the rest.
- There is no `--wait` on `update`. Right after one, the deployment may still report `running`
  from the version before, so look at `patr deployment info api` again a few seconds later, or at
  its logs, before saying the change is live.
- `--runner` moves a deployment to another runner. With volumes, that deletes what is on them,
  so the CLI asks for `-y`: tell the user that first.
- `patr deployment stop api --wait` and `patr deployment start api --wait`.

Roll back to an image it ran before:

```sh
patr deployment history list -d api
patr deployment revert api --to 3f9a2c1d7b40 -y
```

`--to` is a digest from that list, or the start of one. Both `revert` and
`patr deployment delete api` change what is live, so they need `-y`, which is for the user to
ask for.

## Secrets and files

A password or a key doesn't belong in `--env`, where it is stored in the open and shows in
`deployment info`. Put it in a secret and point the variable at it:

```sh
patr secret create db-password --value-file ./db-password.txt
patr deployment update api --env-secret DATABASE_PASSWORD=db-password
```

Have the user write the value to the file themselves, and don't read the file back. The secret
is the file exactly as it is, a newline at its end included, which breaks most values: write it
without one, as `printf '%s' …` does and most editors don't.

A file the container should see is a config mount, and a folder it should keep across restarts is
a volume:

```sh
patr deployment update api --config-mount /etc/app/config.toml=./config.toml
patr deployment update api --volume /var/lib/app
patr deployment config-mount api --path /etc/app/config.toml
```

The last one prints what a mount holds. A deployment with a volume runs a single instance.
