# Workspaces and access

Who can do what in a workspace, and the logins that aren't people. Flags that aren't spelled out
here are in each command's `--help`.

## Workspaces

```sh
patr workspaces
patr workspace info
patr workspace switch acme
patr workspace create staging --no-switch
```

- `workspace info` is the current one, and `-o json` on it gives its ID.
- `-w acme` on any command uses that workspace for that command alone, without switching.
- `workspace create` makes the caller its owner. `--switch` makes it the current one as well.
- `patr workspace delete acme -y` removes the workspace and everything in it, and can't be
  undone. Run it only when the user asks for that by name.

## Roles

A role is a named set of permissions. Every workspace starts with three for each kind of thing,
named like `Deployment: Viewer`, `Deployment: Editor` and `Deployment: Admin`; the others start
with `Container Registry`, `Secret`, `Domain`, `Managed URL`, `Runner`, `Service Account`,
`Workspace` and `Billing`. Use one of those before making a new one.

```sh
patr roles
patr role info "Deployment: Editor"
patr permissions
patr role create releaser --description "Can release, can't delete" --permission deployment::view --permission deployment::edit
```

`patr permissions` lists every permission a role can hold, by the names `--permission` takes.
`role update` adds with `--permission` and takes away with `--remove-permission`.

## Members

A member is a person in the workspace, named by their email.

```sh
patr members
patr member info dana@example.com
patr member grant dana@example.com --role "Deployment: Editor" --on deployment/web
patr member grant dana@example.com --role "Secret: Viewer" --on workspace
patr member revoke dana@example.com --role "Deployment: Editor" --on deployment/web -y
```

- `--on` is where the role applies: `workspace` for everything of that kind in it, or one thing
  as `TYPE/NAME`, where the type is `deployment`, `runner`, `repository`, `secret`, `domain` or
  `managed-url`. A managed URL is named by its URL, as in `managed-url/app.example.com/docs`.
- Grant the narrowest thing that does the job: one deployment before the whole workspace, and
  `Viewer` or `Editor` before `Admin`.
- The owner of a workspace can do everything, and holds no roles to grant or revoke.
- `patr member remove dana@example.com -y` takes them out of the workspace altogether.
- Adding someone new is an invite, which only the dashboard sends.

## Service accounts

A service account is a login for a program, such as a CI job that deploys. It has its own token
and only the roles it is granted.

```sh
patr service-account create ci --description "Deploys from CI" -o json > ci-service-account.json
patr service-account grant ci --role "Deployment: Editor" --on deployment/web
patr service-account info ci
```

- `create` prints the token, once. Sending the output to a file, as above, keeps the token out of
  this conversation: tell the user where the file is, don't read it, and remind them to move the
  token into their CI's secret store and delete the file.
- A new service account holds no roles, so it can do nothing until one is granted.
- `patr service-account regenerate-token ci -y` replaces the token. The old one stops working at
  once, so whatever uses it breaks until it has the new one: ask first.

A program uses the token through two variables, and never logs in:

```sh
PATR_TOKEN="$CI_PATR_TOKEN" PATR_WORKSPACE=072c7bc234fa4f9790a146f31f632857 patr deployment update web --tag v2
```

- `PATR_WORKSPACE` has to be the workspace's ID with a service account's token, not its name.
- `patr login` refuses a token that starts with `patr_sa_`.
- A service account can't manage members, other service accounts or workspaces.
