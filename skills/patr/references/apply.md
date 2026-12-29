# Config files: `patr apply`

`patr apply` makes a workspace match a file. It is the way to keep deployments, domains and
managed URLs in a repository and apply them from CI, in place of a command per change.

```sh
patr apply -f patr.yml --dry-run
patr apply -f patr.yml
```

Always do the dry run first and show the user what it says. It reads the file, looks up everything
the file names, prints `Would create …` or `Would update …` for each resource, and changes
nothing.

## The file

YAML, with a list at the top. Each item has a `type` and the fields of that type. A missing
required key fails the whole file, and so does a key that a deployment or a domain doesn't have,
so a typo there is never silently ignored. A managed URL doesn't check for unknown keys yet, so
read those twice.

```yaml
- type: Deployment
  name: api
  image: registry.patr.cloud/api:v1
  runner: builder
  deploy_on_push: true
  min_horizontal_scale: 1
  max_horizontal_scale: 2
  ports:
    8080: http
  env:
    LOG_LEVEL: info
    DATABASE_PASSWORD:
      fromSecret: eb05e3e5766d4cc1b8a6ac8356fb205a
    RELEASE:
      from_env: GIT_SHA
  startup_probe:
    port: 8080
    path: /healthz
  configs:
    /etc/app/config.toml: ./config.toml

- type: Domain
  name: example.com

- type: ManagedUrl
  sub_domain: app
  domain: example.com
  path: /
  to: deployment
  deployment: api
  port: 8080
```

### `Deployment`

| Key | Required | What it is |
| --- | --- | --- |
| `name` | yes | The deployment's name. One with this name is updated; otherwise it is created. |
| `image` | yes | `registry.patr.cloud/<repository>:<tag>` for Patr's registry, or any other image, as in `ghcr.io/org/app:v2` or `nginx:1.27`. Without a tag it is `latest`. |
| `runner` | yes | The runner's name. |
| `deploy_on_push` | yes | Whether a push of that tag to Patr's registry deploys it. |
| `min_horizontal_scale`, `max_horizontal_scale` | yes | The fewest and the most instances. |
| `ports` | no | A map of port to `http`. |
| `env` | no | A map of variable to value. |
| `startup_probe`, `liveness_probe` | no | A `port`, which has to be one of `ports`, and a `path`. |
| `configs` | no | A map of the path the container sees to a file on this machine, read from the folder the command is run in. |

On a self-hosted Patr, Patr's registry is the server's own, as `patr registry url api` prints
it: `patr.example.com/<workspace ID>/api:v1`.

A value in `env` is one of three things: text; `fromSecret` with a secret's ID, which
`patr secret info db-password -o json` gives; or `from_env` with the name of a variable in the
environment `patr apply` runs in, which is how CI passes a commit or a tag in. `from_env` works
the same on `name`, `image`, `runner`, the scales and `deploy_on_push`.

### `Domain`

Only `name`. A domain can't be changed once it exists, so apply leaves an existing one alone. It
still has to be verified before a managed URL can use it (`references/deploy.md`).

### `ManagedUrl`

`sub_domain` (`@` for the domain itself), `domain` and `path`, then `to` and what goes with it:

| `to` | With |
| --- | --- |
| `deployment` | `deployment`, by name, and `port` |
| `proxy_url` | `url`, and `http_only` when the other side has no HTTPS |
| `redirect` | `url`, and `permanent_redirect` and `http_only` when wanted |

## What to know before applying

- **The file is the whole truth for what it declares.** An update rewrites every field, so a
  variable, a port or a config mount that the deployment has and the file leaves out is removed.
  Before applying over something that was set up by hand, compare it with `patr deployment info`.
- **It never deletes a resource.** Something taken out of the file stays in the workspace until
  it is deleted with its own command.
- **Order matters.** Resources are applied from the top, so a domain goes above a managed URL on
  it, and a deployment above a managed URL to it. A dry run of a file that creates both fails on
  the second, since the first doesn't exist yet: that is expected the first time.
- **Some things aren't in a file**: repositories, secrets, runners, roles, members and service
  accounts are made with their own commands, and volumes are set with `deployment update`.
  Applying keeps a deployment's volumes as they are.
- **A deployment can't move to another registry.** Changing `image` from one registry to another
  fails. A new tag is fine.
- **In CI**, give it a service account's token: `references/access.md`.
