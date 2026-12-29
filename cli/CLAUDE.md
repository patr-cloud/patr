# cli/CLAUDE.md

The `patr` CLI — talks to the Patr API and manages on-host runners (systemd-installed Docker workers). Binary `patr`, crate `cli`, entry `src/main.rs`. Run with `cargo patr`. See root `CLAUDE.md` for workspace-wide rules.

## Layout

- `commands/` — one module per command. Top-level commands (`login`, `logout`, `apply`, `upgrade`, `uninstall`, …) sit directly under it; workspace-scoped ones under `commands/workspaced/{workspace,deployment,container_registry,runner,secret,domain,managed_url,role,permission,member,service_account}/`.
- `command.rs` — the `Command` trait, `CommandResult` and the three things a command can hand back (`Output<J>`, `Stream<T>` and `Bytes<J>`), `NoJson` and `OutputType`. `context/` — `LocalContext`, `AuthContext`, `WorkspaceContext`. `tui/` — a command's inputs and how the missing ones are asked for (`form.rs`), one prompt per input kind, `Group`, `TuiStruct`, `Searchable` and the patch types (`patch.rs`). The derives are in `macros/src/tui/`: `command.rs`, `tui_group.rs` and `tui_struct.rs`, with what they share (`Tui`, `Kind`, `Input`, and `Spec`, which is what a field's code is generated from) in `mod.rs`. `attribute.rs` parses `#[tui(…)]`, and the code of each kind is generated in `scalar.rs`, `collection.rs` (`map` and `list`) and `nested.rs` (`group` and `struct`), patches included.
- `utils/` — anything reused across ≥2 commands, re-exported through the `prelude` in `lib.rs`. `storage.rs` (`AppState` + disk IO), `client.rs` (`make_request` — the single HTTP entry point, and `make_stream_request` for stream endpoints, each given the instance to send to), `sanitise` and `format_log_line` (see "Output"), `resources_info` (one `GetResourcesInfo` for the names and types of any resources), `every_page` (reads a whole list, a page at a time; anything that lists goes through it, since a request without a `page` is the first 20), and what the commands that wait share (`WAIT_POLL_INTERVAL`, `at_least_one_second`, `check_timeout`, `wait_for`; see "Deployment lifecycle"). Single-use helpers stay co-located with their command.

## Command anatomy

One struct per command, holding its inputs, with `#[derive(Command)]` and an `impl Command`:

```rust
/// Delete a deployment
#[derive(Command)]
pub struct DeleteDeployment {
	/// The deployment to delete
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteDeployment {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { deployment: deployment_id, yes } = self;
		…
	}
}
```

- The derive generates `<Name>Args` (the `clap::Args`, with the context's flags flattened in), `<Name>Inputs` (one `Input<T>` per field) and `<Name>Args::run(global_args, state)`. Wire a command by re-exporting `<Name>Args` from the parent `mod.rs`, adding it to that `Subcommand` enum, and adding an arm `args.run(global_args, state).await` to its dispatcher. Every dispatcher returns `Result<Output<serde_json::Value>, AppError>`. Subcommand enums are `#[command(rename_all = "kebab-case")]`.
- `type Context` says what the command runs with, and adds its flags **after the subcommand** (`patr deployments -w acme`, not `patr -w acme deployments`). `LocalContext` adds none: it has the saved `state`, the output type, `interactable()` and the `server` that `--server` named, if it named one. `ServerContext` adds none either, and has `instance`, the server the command talks to, which it works out when it is built (see "Which server"). `AuthContext` adds `--token`/`PATR_TOKEN` on top and has `actor.token()`, which falls back to the login saved for that server (`NotLoggedIn` without one). `WorkspaceContext` adds `-w/--workspace`/`PATR_WORKSPACE` (ID or name) on top and has `workspace_id` and `workspace_name`; without `-w` it's the workspace saved in that login, unless `--token` was given, and a service-account token needs the ID. With neither, a user on a terminal picks one from a list; anything else is `MissingInput` for `--workspace`. Building it always reads the workspace, which is where the name comes from: `GetWorkspaceInfo` for an ID, given or saved, and `ListUserWorkspaces` for a name or the list. So every command that works on a workspace makes that one request before anything else, even one that then fails on its inputs, and a saved workspace that is gone fails there with the API's error. Text shown to the user names the workspace by `workspace_name`, never by its ID; the ID is only printed where it is part of something real, like an image's path in the registry. Each derefs to the one before it. The root flags are `-o/--output-type` (`PATR_OUTPUT_TYPE`) and `--server` (`PATR_SERVER`), both clap globals in `GlobalArgs`, so they go before or after the subcommand.
- `execute(self, ctx)` destructures `self` on the first line of its body (`let Self { .. } = self;`), never in the parameter list.
- `prepare(inputs, ctx)` is optional. It runs after the flags are parsed and before anything is asked, to set inputs from other inputs, to fail early, or to ask its own questions (see "Guided questions") (`inputs.x.get()`, `.fill(value)` which a given flag wins over, `.set(value)`).
- `run` goes: refuse an unsupported output type → build the context → turn flags into inputs (resolving `search` names) → `prepare` → ask for the required inputs that are still missing → `execute` → print what it handed back (`CommandResult::print`). It returns what it printed, which is what the tests read; `main` prints errors only.
- `runner setup` without `new`/`reconnect` is the one hand-written dispatcher: it asks which, then runs that command. When it can't prompt, it is `MissingInput` for `new|reconnect`.

### Inputs — `#[tui(<kind>, <modifiers>)]`

Every field has exactly one `#[tui(…)]`. Its name is the flag (`min_scale` → `--min-scale`), and the first paragraph of its doc comment is its `-h` text, what it is asked for with when it is missing, and what `MissingInput` says it is for; `--help` prints the paragraphs after it too.

| Kind | Field type | Notes |
| --- | --- | --- |
| `text` | `String` | |
| any of `text`, `number`, `select`, `file`, `search` | `Patch<T>` of that kind's type | the flag sets it and `--clear-x` unsets it (see "Updates and patches") |
| `number` | any `FromStr + Display` number | `validate = path` to a `fn(&T) -> Result<(), AppError>` |
| `secret` | `String` | never shown; `hide_env_values` is set for it |
| `flag` | `bool`, `Option<bool>`, `Confirmation` | `bool` is `--x`; `Option<bool>`, or a `bool` with a `default`, also gets `--no-x`, and with an `env` takes `--x=false` too; never asked for |
| `select` | a `clap::ValueEnum` | |
| `file` | `PathBuf` | completes paths |
| `search = Type` | `<Type as Searchable>::Id` | given by name or ID, and picked from a list when it is asked for; `scope = field` narrows it by an earlier, required field |
| `map` | `BTreeMap<K, V>`, `MapPatch<K, V>` | repeatable `KEY=VALUE`; `separator = ':'` changes the `=`; never required; a `MapPatch` also gets `--remove-x KEY` |
| `map(file)` | `BTreeMap<K, PathBuf>`, `MapPatch<K, PathBuf>` | a `map` whose values are paths, which complete as a `file` does on the command line |
| `list(<kind>)` | `Vec<T>`, `Option<Vec<T>>`, `ListPatch<T>` | `<kind>` is `text` (`Vec<String>`) or `search = Type` (`Vec<<Type as Searchable>::Id>`); repeatable and comma-separated (`--x a --x b`, `--x a,b`); a `Vec<T>` needs at least one item, an `Option<Vec<T>>` is `None` without any; a `ListPatch<T>` is never required and also gets `--remove-x` |
| `group` | an enum with `#[derive(TuiGroup)]`, or an `Option` of one | the flag takes the variant; each field of the variants is a flag of its own (see "Groups") |
| `struct` | a struct with `#[derive(TuiStruct)]`, or an `Option` or a `Patch` of one | no flag of its own; each field of the struct is a flag prefixed with the field's name (see "Structs"); a `Patch` also gets `--clear-x` |

Modifiers: `positional`, `short = 'x'`, `alias = "…"` (repeatable), `env = "…"`, `default = <expr>`, plus `scope`, `validate` and `separator` on the kinds above. A positional takes no `short`, `alias` or `env`, and a `flag` can't be one. A `list` takes `short`, `alias` and `env` (comma-separated in the variable) only: it can't be `positional`, and has no `default` or `scope`. A `group` takes `short`, `alias` and `env` for the flag that picks the variant, and can't be `positional` or have a `default`. A `struct` takes no modifiers.

- **Required comes from the type.** A field that isn't `Option<T>`, `bool` or a map is required; `Option<T>` is optional. A `default` fills a required field unless the flag is given, so it never comes up as missing. It is filled in after clap has parsed, so `--help` prints no `[default: …]`: say it in the doc comment where it matters (`--timeout`). A list with no items counts as not given: a `Vec<T>` is then missing like any other required input (`role create --permission`), and an `Option<Vec<T>>` is `None`, never `Some(vec![])`.
- **A list that is asked for** is asked for one item, with the text prompt or the `search` picker, since that is what makes a required one no longer missing; the rest are given by flag, or by a command that asks for itself (`role create`). In `prepare`, a `list(search = X)` input is an `Input<Vec<(Id, String)>>`: each ID with what it is shown as.
- **The positional is the thing the command is about, whether it exists yet or not** (`registry create X`, `deployment delete X`). It is one value. Everything that describes or configures it is a flag. The exception is `rename`, which takes the target and then its new name (`workspace rename old new`). A resource gets a `rename` only when its name is the one thing that can change; anything with more gets an `update` with `--name` (`secret update X --name Y`).
- **A scope is a flag**, never a second positional: `registry image delete -r repo <digest>`.
- **Env vars are always declared explicitly, with their full name** (`env = "PATR_DEPLOYMENT_IMAGE"`), and never on a positional. Nothing derives one from the field name.
- **Aliases are kept and added liberally**, on flags (`alias = "repo"`) and on subcommands (`alias = "ls"`, `alias = "rm"`). Except one that reads as another command: `uninstall` lost `delete`, a slip away from deleting something else.

### Groups — `#[tui(group)]` and `#[derive(TuiGroup)]`

A group is an input that is one of several variants, each with its own inputs: what a managed URL does (`managed_url::UrlType`). The enum has `#[derive(TuiGroup)]` and a doc comment, and each variant holds named fields with a `#[tui(…)]` each, as a command does.

- **Flags.** The field's flag takes the variant in kebab-case (`--type proxy-deployment`). Every field of a variant is a flag of the command with no prefix (`--deployment`, `--port`). A field that several variants declare is one flag, and must have the same type and the same `tui` in each (a compile error otherwise); only its doc comment may differ. `--help` lists the variant flag and these under the enum's doc comment as a heading, each ending in the variants it goes with (``(for `proxy-url`, `redirect`)``).
- **Inside a variant** the kinds are `text`, `number`, `secret`, `flag`, `select`, `file` and `search`, with `short`, `alias`, `default` and `validate`. Not `map`, `list`, `group` or `struct`, and no `positional`, `scope` or `env`. A `secret` shows as `***` in the `Debug` of the generated args, as on a command. Every `search` in a group is looked up with the context of the first one, which the command's context has to be or deref to (`LocalContext` without any).
- **Resolution.** A flag that only belongs to other variants than the one given is `InvalidInput` (`` `--port` can't be given with `--type redirect` ``), before anything is looked up. The variant is never inferred: variant flags without it leave the variant missing, even on an `Option<Group>`. The required fields of the picked variant are required inputs of the command, listed in `MissingInput`.
- **Asking.** The variant is asked for with the `select` prompt, and then each required field of that variant with its own.
- **`prepare`** sees `<Enum>Inputs`: `inputs.r#type.variant` is the `Input<<Enum>Variant>`, and each field of any variant is an `Input<T>` beside it (`inputs.r#type.port.fill(80)`).
- **What the derive generates.** `<Enum>Variant` (the `ValueEnum` the flag takes), `<Enum>Args` (the `clap::Args` of the variants' fields), `<Enum>Inputs` with an async `new(ctx, flag, variant, args)`, and `impl tui::Group`, which has the shape of `Form`: `missing`, `ask` and `finish` over `Inputs`. The Command derive finds the three types by adding the suffix to the field's type path (`super::UrlType` → `super::UrlTypeArgs`), so import them along with the enum, and the field's type has to be a plain path.

### Structs — `#[tui(struct)]` and `#[derive(TuiStruct)]`

A struct is a few inputs taken together, which a command can take more than once: a deployment's probes (`deployment::create::Probe`, as `startup_probe` and `liveness_probe`, and as a `Patch` of each in `deployment update`). The struct has `#[derive(TuiStruct)]`, and each field has a `#[tui(…)]`, as on a command.

- **Flags.** Each field is a flag named after the command's field and then its own (`--startup-probe-port`, `--startup-probe-path`). The struct doesn't know the prefix, so its flags are built with clap's builder at run time instead of its derive: `<Struct>Args::augment(cmd, prefix, heading)` adds them and `from_matches` reads them, and for each `struct` field the Command derive generates a `clap::Args` that calls both with its prefix, named after the field (`StartupProbeFlags`). `--help` lists them under the command field's doc comment as a heading, each with the struct field's doc comment.
- **Inside a struct** the kinds are `text`, `number`, `secret`, `flag`, `select`, `file` and `search`, with `default` and `validate`. Not `map`, `list`, `group` or `struct`, and no `positional`, `short`, `alias`, `scope` or `env`. A `flag` with a `--no-` form has it before the prefix (`--no-startup-probe-…`). Every `search` in a struct is looked up with the context of the first one, as in a group.
- **Required comes from the type, twice.** A field of the struct is set when it has a value, or, with a `default`, when its flag was given. An `Option<Struct>` with no field set is `None`. Once one is set, or always for a plain `Struct`, the struct's required fields are required inputs of the command, listed in `MissingInput` by their full flag.
- **Asking.** Each required field that is missing is asked for with its own prompt.
- **`prepare`** sees `<Struct>Inputs`, with an `Input<T>` per field (`inputs.startup_probe.port`).
- **What the derive generates.** `<Struct>Args`, `<Struct>Inputs` with an async `new(ctx, flag, args)`, and `impl tui::TuiStruct`, which has the shape of `Group`: `missing`, `ask` and `finish` over `Inputs`, each also told whether the struct is required. The Command derive finds the two types by adding the suffix to the field's type path, so import them along with the struct, and the field's type has to be a plain path. A `MissingFlag`'s `flag` is a `String` because these are put together at run time.

### Updates and patches — `MapPatch`, `ListPatch`, `Patch`

The update endpoints replace the whole object, so an `update` command reads the current one and sends all of it back (`deployment update`, `role update`, `service-account update`). Its inputs are all optional, and say what to change:

- **`Option<T>`** for a value that is replaced whole and always has one: `name.unwrap_or(current.name)`.
- **A patch type** (`tui/patch.rs`, in the prelude) for a field that changes part of a collection, or can unset a value. The derive tells from the field's type, with no attribute. `execute` can't put a patch in the request without `merge`, which takes the current value and returns the new one: `ports: port.merge(current.ports)`.

| Type | Kind | Flags | `merge` |
| --- | --- | --- | --- |
| `MapPatch<K, V>` (`set`, `remove`) | `map`, `map(file)` | `--env K=V` sets; `--remove-env K` removes, repeatable and comma-separated | the current map without the removed keys, then with the entries set |
| `ListPatch<T>` (`add`, `remove`) | `list(text)`, `list(search = X)` | `--volume /data` adds; `--remove-volume /data` removes, both repeatable and comma-separated, and a `search` is by name or ID in both | the current list without the removed items, then the added ones that aren't in it |
| `Patch<T>` (`Keep`, `Set`, `Clear`) | `text`, `number`, `select`, `file`, `search`, `struct` | `--description X` or the struct's flags set it; `--clear-description`, `--clear-startup-probe` unset it; neither keeps it | the current value, replaced or unset |

- **Rules the framework holds.** A patch is never required or missing. `short`, `alias` and `env` go to the flag that sets or adds; the other is always the long name with `remove-` or `clear-` before it. A key or an item given to both flags is `InvalidInput` naming it, and so is `--clear-x` with the flag it clears, or with any flag of the struct. With some of the struct's flags, the rest of its required fields are missing inputs, as for an `Option<Struct>`. A patch type on another kind, as a positional, or in a `TuiGroup` or a `TuiStruct`, is a compile error. `Patch<T>` doesn't go with `secret`, `flag`, `map`, `list` or `group`, and takes no `scope` or `default`.
- **`prepare`** sees a `MapPatchInput<K, V>`, a `ListPatchInput<T>` (`ListPatchInput<(Id, String)>` for a `search`, each ID with what it is shown as) or a `PatchInput<I>`, where `I` is the `Input<T>` of a value or the `<Struct>Inputs` of a struct. Each has `is_given()`, true when either of its flags was given. A command that asks for the change itself hands it over with `set`: `set(add, remove)` on a list, and `set(input)` on a `PatchInput`, which is then `Set`, or `Clear` when the input holds nothing. A `PatchInput` derefs to its input to read it. A patch is never asked for by the framework. To edit a config mount, print it with `deployment config-mount`, edit the file, and set it again with `--config-mount`.
- **An update command.** Without any of the flags that change something, it is `InvalidInput` (`nothing to update: …`) when it can't prompt, and on a terminal it asks what to change (see "Guided questions"): in `prepare`, by setting its inputs as the flags would have, except `deployment update`, which asks in `execute` and sends what it was told. With flags it never compares against the current value, so giving the same flags again sends the same request. `execute` always reads the current value, merges every input into it, checks what needs the merged value, and sends the whole object. A command that asks a confirmation there asks it first and reads once more after it (`deployment update` on a move to another runner), so what it sends back is merged into what is there when the question is answered. What the command doesn't expose is carried over (a deployment's machine type). `service-account update`, `secret update` and `managed-url update` are smaller: they check for nothing to update in `execute`.
- **`deployment update`.** The API has one map of variables: `--env` and `--env-secret` both set into it, and `--remove-env` removes a variable whether it holds a value or comes from a secret, so there is no `--remove-env-secret`. A key set by both is `InvalidInput`; a key that `--remove-env` names and `--env-secret` sets ends up as the secret, since setting wins. `execute` takes the current map without what `--remove-env` names, then sets `--env-file`, `--env` and `--env-secret` over it in that order. Moving to another runner with volumes is confirmed (`-y`), since the runner it leaves deletes them. Removing a volume isn't: what is on it stays on the runner, where adding the path again finds it, until the deployment is deleted or moved.

### `#[command(…)]` on the struct

- `validate = path` — a `fn(&Self) -> Result<(), AppError>` run once every input is set.
- `form = false` — the framework asks for nothing: a missing required input is `MissingInput` even on a terminal, naming every one that is missing, as any command does when it can't prompt. For commands with nothing to ask (no inputs, only switches and optional values), for a wait that must never stop to ask, and for the ones that ask for themselves, in `prepare` or `execute` (see "Guided questions").

### When it prompts

`ctx.interactable()` is the one test: stdin and stderr are a terminal, the output is text and `CI` isn't set. Never check `is_terminal()` yourself. There is no form and no `--interactive`: everything is a question on its own line, asked only for what is missing.

- Every required input given → no prompt.
- Some missing and not interactable → `MissingInput`, naming each missing flag.
- Some missing and interactable → each one is asked for on its own with its kind's prompt, one after another in the order they are declared, until none is. Leaving one unanswered is `Aborted` (`tui::form`, over the `missing` and `ask` the derive generates for the command).
- `form = false` → neither of the last two: a missing input is `MissingInput` on a terminal too, unless the command asks for it itself.

### Guided questions

A command that has more to ask than its missing required inputs asks for itself, in `prepare`, with `form = false`. The framework only asks for what is required, with the flag's own description: it can't ask for an optional input, make one question depend on another, offer a list to tick, or ask something at the end. The rules they all hold to:

- **When.** A create asks when a required input is missing. An update asks when none of the flags that change something was given, after its target is picked. With those given, nothing is asked, as on any other command, and without a terminal the errors are the usual ones.
- **What.** Short labels (`Name`, `Role`, `Permissions`), in the order a person would give them. A flag that was given skips its question. An update shows the current value to edit, and sets only what was changed.
- **Leaving.** Esc on a question is `Aborted`, and so is leaving a required one empty. An update that changes nothing is `InvalidInput` (`nothing was changed`).
- **Prompts.** The kinds' own (`crate::tui::text`, `search`, `secret`, `file`), or `inquire` directly where a question needs a help line, a validator or its own choices. A choice is an enum with a `Display`, matched on, and a row of a list that was loaded is a struct with one that holds what it stands for (`RunnerChoice`, `WorkspaceChoice`); never an index into a list of strings, or a label compared as a string. The framework's own prompts and `runner setup`'s hold to this too.

What each asks:

- **`login`**: `Log in to`, with `Patr Cloud` and `A self-hosted Patr` (`login::ServerChoice`), unless `--server` named the server, and for the second, `Address`, which is asked again until it is the address of one. `login::execute`, a hand-written dispatcher like `runner setup`'s, asks them before the command runs and hands the answer on as `--server`, so the command itself keeps the framework's form for its token.
- **`role create`**: Name, Description (empty for none), then Permissions, on a list of every permission that typing narrows down, where at least one has to be ticked (`role::pick_permissions`). **`role update`**: the same three, with the current name and description to edit and the current permissions ticked.
- **`service-account create`**: Name, Description. **`service-account update`**: the same, with the current ones to edit.
- **`secret create`**: Name, in `prepare`, then the value, hidden, in `execute`, unless `--value` or `--value-file` gave it. **`secret update`**: Name, with the current one to edit, then `Change its value?`, and the value, hidden, on a yes.
- **`member grant`** and **`service-account grant`**: whichever of the three is missing. The member is picked from a list of the members' emails, without the owner, whose access doesn't come from roles (`member::pick_member`) and the service account from the workspace's; the role is picked; and `Grant it on` asks for the whole workspace or a type of resource, then for one of that type (`role_binding::ask_binding_resource`, which hands back what `--on` takes). A type the workspace has none of goes back to the question and says so.
- **`member revoke`** and **`service-account revoke`**: the member or the service account, then, when neither `--role` nor `--on` was given, which of the roles they hold to revoke, on a list of them as they are printed (`role_binding::pick_binding`); one that holds none is `InvalidInput`. With only one of the two given, the other is asked for as `grant` asks. The confirmation comes after, in `execute`, as before.
- **`managed-url create`**: Sub-domain, Domain (picked; one that isn't verified ends the command there, with how to verify it, and not after the last question), Path, then what it does (`managed_url::ask_url_type`): `What should it do?`, and for a deployment the deployment and one of the ports it exposes, picked, or for the other two the URL and their yes or no questions. The choices are `UrlTypeVariant`, which has a `Display` for them. **`managed-url update`**: Path, with the current one to edit, then `It does this now: …. Change that?`, and the same questions on a yes. With `--type` given, it asks for what that type still needs.
- **`deployment create`**, when its name, its image or its runner is missing:

  - **Name**, then **where the image is**: the Patr registry (a repository picked from the workspace's; a workspace with none goes back to the question and says so), Docker Hub (`docker.io`), or another registry. The last two ask for the **image** as `--image` takes it, so it can hold its tag, and without `--registry` it has to start with its registry. **Tag** is asked unless the image named it.
  - **Runner**, picked from the workspace's.
  - **Ports**, one at a time until an empty answer, all `http`, which is the only type there is.
  - **Environment variables**, on a list of the ones set so far, each with its value (the first 60 characters of a long one) or the secret it comes from (`deployment::create::ask_variables`). Below them it offers to add one with a value, add one from a secret picked from the workspace's, or import a dotenv file, which leaves the ones already set as they are. Picking a variable asks whether to change it or to remove it. A name is set once, so it can't hold both a value and a secret. It is skipped when any of `--env`, `--env-secret` and `--env-file` was given.
  - **Start the deployment now?**, and when yes, **Monitor the deployment till it's running?**, which are `--deploy-on-create` and `--wait`.

  Scale, `--deploy-on-push`, probes, config mounts, volumes and the timeout of the wait are flags only.

- **`deployment update`** isn't a line of questions but a list, since someone updating wants to change one thing and not walk through them all (`deployment::update::ask_changes`): `What do you want to change?` lists the name, the tag, the runner, the instances, the ports and the environment variables, each with what it holds and `(changed)` once it differs, then `Save` and `Cancel`. They are the parts `deployment create` asks for; `--deploy-on-push`, the probes, the config mounts and the volumes are flags only here too. Picking a part asks for it: a value to edit, the runner, picked, or a list of its own for the ports and the variables. A port a probe checks can't be taken away. It runs in `execute`, on the deployment as it was just read, and `Save` sends that with the changes in it, after the confirmation on a move to another runner. So, unlike with flags, a change someone else makes while the list is open is overwritten, as it is from the dashboard. With nothing changed, `Save` says so and stays, and so does a save that is refused, by the API or at that confirmation, with why. `Cancel` and Esc are `Aborted`.
- **The variables list** is shared by `deployment create` and `update` (`deployment::edit_variables`), which starts from none or from what the deployment holds.
- **`member info`** and **`member remove`**: the member, picked as `grant` picks one; `info` lists the owner too.

So every command works entirely from flags. A prompt a command writes itself must hold to the same rule: check `ctx.interactable()`, and propagate the `inquire` error with `?` (it becomes `AppError::Aborted` when the prompt was cancelled, and `AppError::Prompt` when it couldn't be shown).

- **Confirmations:** a `Confirmation` field (`#[tui(flag, short = 'y')] pub yes: Confirmation`) with `ctx.confirm("…?", &yes)?`. Given → goes ahead. Not interactable → `ConfirmationRequired` naming the flag. Declined → `Aborted`. Every destructive command has one. On something in a workspace, its question names what is deleted and the workspace it is in, by `ctx.workspace_name`; a repository or an image is named by its path in the registry, which holds the workspace's ID.
- **Optional yes/no:** `ctx.ask("…?", default)?` returns `default` when it can't prompt. One whose answer has a flag is an `Option<bool>` (`--x`/`--no-x`), asked only when neither was given and the command can prompt: `ctx.interactable() && ctx.ask(…)?`, so without a terminal it is a no (`runner service install --start`, `workspace create --switch`). `workspace create` asks it after the workspace is created, since the question is about a workspace that exists: leaving it is `Aborted` with the workspace created, and `--switch` without a login saved for the server is refused before anything is.

### `Searchable`

Anything named by name or ID implements `Searchable` (`tui/searchable.rs`): `KIND`, `Context`, `Id`, `Scope` (`()` unless something narrows it, like an image's repository), `page(ctx, scope, query, page)` and `name()`; `label()` when the list needs more than the name. Input that parses as the `Id` is used as is; a name has to match exactly one (`NotFound`, or `InvalidInput` when several do). An `Id` that is a `String` always parses, so an image's digest or tag and an entry of a deployment's history are never looked up here, and what was given reaches `execute` as it is. The impls live in the resource's own `mod.rs` under `commands/` (`deployment`, `deployment/history`, `runner`, `container_registry`, `container_registry/image`, `workspace`, `secret`, `domain`, `managed_url`, `role`, `permission`, `service_account`). A managed URL has no name of its own, so its impl is on `managed_url::NamedManagedUrl`, which names it by the URL it serves (`app.example.com/path`). That URL is the `name` `GetResourcesInfo` returns for it, so the CLI never composes one itself. The API can't search on that, so a lookup by URL lists them (narrowed by path when the URL has one) and matches here, with one `GetResourcesInfo` for the URLs they serve. A member isn't one: the member commands take the full email or the user ID as plain text and find it in the member list, since the API has no username. Permissions aren't paged by the API, so theirs filters the one response. Outside the derive, call `crate::tui::resolve::<T>(ctx, &scope, given)`.

### Role bindings

`member` and `service-account` have `grant <principal> --role <role> --on <resource>` and `revoke` (with `-y`). On a terminal, what isn't given is asked for (see "Guided questions"). The API replaces a principal's whole list of bindings, so both read it, change the one binding and write it all back, and `revoke` reads it again once its confirmation is answered, so a change made while the question was open isn't undone; a service account's name and description are carried over too. `--on` is `workspace`, `TYPE/NAME-OR-ID` (`deployment`, `runner`, `repository`, `secret`, `domain`, `managed-url`) or a bare resource ID, parsed by `role_binding::resolve_binding_resource`. It splits at the first `/` only, so a managed URL is `managed-url/app.example.com/path`. Bindings are printed as `Editor on deployment web`, with a space where `--on` has the `/`, using `role_binding::{role_names, resource_names, binding_text, resource_text}` (`commands/workspaced/role_binding.rs`): `ListAllRoles` once, a page at a time, and one `GetResourcesInfo` per command, never a request per binding. A binding on a managed URL prints as `Editor on managed-url app.example.com/path`, from the same `GetResourcesInfo` call. A name that can't be looked up prints as ``role ID `…` `` or ``resource ID `…` ``, which is also what a resource the caller can't view prints as, since `GetResourcesInfo` doesn't name those.

## Output — `Output<J>`, `Stream<T>` or `Bytes<J>`, never `json!`

`execute` returns its `type Output`, which is one of the three things that implement `CommandResult`. Most commands return `Output { text, json }`: `text` is printed to stdout for the default `OutputType::Text` (`comfy_table` for tables), `json` for `-o json` / `-o pretty-json`.

**Do not use `serde_json::json!`.** `json` is a typed value: a small local `#[derive(Serialize)]` struct, or an API response type — a named struct is the schema; `json!` drifts. Nothing to return → `ApiSuccessResponseBody::empty()`. A command with no JSON at all returns `Output<NoJson>`, and `-o json` on it is refused before it runs.

**`Stream<T>`** is the output of a command whose items arrive over time (`deployment logs`, `runner logs`): `items`, a `BoxStream` of `Result<T, AppError>`, and `text`, a `fn(&T) -> String`. Each item is printed and flushed as it arrives, as its text on a line, or as one compact JSON object on a line (NDJSON) for both `-o json` and `-o pretty-json`, never an array. An error in the stream ends the command with it, after the items before it. A closed stdout (`| head`) ends it quietly. `run` returns an empty `Output` for one, so a test that wants what it printed runs the binary and reads its stdout (see "Verification").

**`Bytes<J>`** is the output of a command that prints something to be redirected to a file (`deployment config-mount`): `bytes` and `json`. As text, the bytes are written to stdout exactly as they are, with no newline after them, no trimming, no sanitising and no conversion, so what isn't UTF-8 is written too. A closed stdout ends it quietly. Under `-o json` and `-o pretty-json` it prints `json` as an `Output` does, and `Bytes<NoJson>` refuses them. `run` returns the bytes as text, with what isn't UTF-8 replaced, and the JSON. So there are three: `Output` for a result, `Stream` for items that arrive over time, and `Bytes` for contents that must come out untouched.

**Text a workload or a user wrote goes through `sanitise`** before it is printed as text, so it can't drive the terminal. So far that is log lines, the values of a deployment's variables in `deployment info`, and every error `main` prints as text, an API's message included, since a self-hosted instance writes those; names and descriptions are still printed as they come. Escape sequences are taken out, colours included; any other control character becomes `U+FFFD`; `\n` and `\t` are kept and `\r\n` becomes `\n`. JSON output is never sanitised.

**Logs.** `deployment logs <deployment>` and `runner logs <runner>` take `-n/--limit` (`--tail`, 1 to 500, default 100), `-s/--search` and `-f/--follow`, and both return a `Stream`, so `-o json` is NDJSON with or without `--follow`. Without `--follow` it is one `Get…Logs`, which is oldest first. With it, it is the stream endpoint alone with the same `limit` and no `start_time`, as the dashboard's live view does: the server opens with the newest lines and carries on, so there is no seam to dedupe. `--search` can't go with `--follow`, since the stream endpoints don't take one. A lost connection ends the command with an error; nothing reconnects. A line is its RFC 3339 timestamp in UTC, a space, and the sanitised message, as `utils::format_log_line` formats it.

## Deployment lifecycle

**`--wait`** is on `deployment create`, `start` and `stop` only. Once the API takes the change, `deployment::wait_for_status` reads `GetDeploymentInfo` every `WAIT_POLL_INTERVAL` (2 seconds, in `utils`) until the deployment is `running` (`create`, `start`) or `stopped` (`stop`). No other status ends it: `crashing`, `image_pull_failed`, `unreachable` and the rest are waited through like `deploying`, since what gets the deployment there can come from somewhere else while the command waits (a push, the dashboard, another terminal), as with `kubectl rollout status`. It waits for up to `--timeout <seconds>` (default 300, at least 1), and running out of it is the only way the wait itself fails, as a `RunnerError` saying which status it is still in; a read that fails ends the command with its own error. `--no-timeout` waits indefinitely. Either without `--wait` is `InvalidInput`, and so are the two together, checked in `prepare` by `deployment::check_wait`. Each status it goes through is a line on stderr when the output is text, which is how a user sees that it is crashing, and nothing is printed under `-o json`; stdout holds only the result, whose text says the status it reached. `create --wait` with `--no-deploy-on-create` is `InvalidInput`.

- **`deployment update` and `revert` have no `--wait`.** The API's status doesn't say which spec or image it is of, so a deployment that is `running` may still be running the old one, and a wait would return before the rollout starts.
- **`deployment wait <deployment> --for <status>`** waits for the deployment to be in any one of the statuses given (`--for running,crashing`, or `--for` more than once), with the same `--timeout`/`--no-timeout`, and returns at once when it is already in one. A status is spelled in snake case, as `models` displays it (`health_check_failing`), and is parsed by `models`' `DeploymentStatus::from_str` as it is, so there is no list of them in the CLI and a new one needs no change here. One that doesn't parse, such as a kebab-case one or the camelCase of the API's JSON, is `InvalidInput` for `--for`, from the command's `validate`; `models` can't enumerate them, so the message points at `deployment info`. The text names the status it reached, and the timeout error the ones it waited for (`` `web` wasn't running or crashing after 300 seconds, and is still deploying ``). Its JSON is the `GetDeploymentInfoResponse` it last read. It is how to wait after an `update` or a `revert`, with the same caveat: right after one, a running deployment still reads `running` from the old version, so the wait can return before the rollout starts.
- **`runner wait <runner> --for connected|disconnected`** takes one of the two, as a `select`, and is the same loop over `GetRunnerInfo`'s `connected`, with the `GetRunnerInfoResponse` it last read as its JSON.
- **Neither asks for anything** (`form = false`): no picker and no prompt, so a missing `<deployment>`, `<runner>` or `--for` is `MissingInput` even on a terminal. `deployment wait`'s `validate` still runs.
- **What they share is in `utils`:** `wait_for(ctx, targets, timeout, read)` is the one loop, where `read` hands back what it read with its name and its status as text, and `targets` are the statuses to stop at any one of. `check_timeout` refuses `--timeout` with `--no-timeout`, and `at_least_one_second` is the `validate` of every `--timeout`.

**`deployment config-mount <deployment> --path <path>`** (`mount`, `-p`) writes what one config mount holds and nothing else, as a `Bytes`, so `> file` saves it byte for byte, text or not, and `deployment update --config-mount PATH=FILE` sets it again after an edit. It isn't sanitised, so a mount that holds escape sequences reaches a terminal as it is. `-o json` has it as `{ path, contents }` with the contents in base64, as the API gives them. A path that isn't mounted is `NotFound`.

**History.** An entry of a deployment's history is identified by its image digest, which is what the three endpoints take. `deployment history list -d <deployment>` and `deployment history delete -d <deployment> <digest>` are a nested group as `registry image` is, with the deployment as a flag. `deployment revert <deployment> --to <digest>` is about the deployment, so that is its positional. `list` prints the first 12 characters of each digest without its algorithm, the full one under `-o json`, and marks the one that equals the deployment's `current_live_digest`. `--to` and `<digest>` take a whole digest or the start of one, at least 7 characters of it, with or without `sha256:`, matched against every page of the history by `deployment::find_deploy`: none is `NotFound`, several is `InvalidInput`. Both confirm (`-y`). The API deletes the entry of the image that is live like any other, so the confirmation says when it is that one.

## State

`AppState` is persisted to `~/.local/share/patr/cli/config.json` (`utils::storage`), mode `0600` since it holds tokens. Debug builds save to the repo's `config/cli.json` instead, and `CONFIG_PATH` overrides both. `load()` reads that one file and no other (`AppState::path`): a login is a token and the server it is for, so two files laid over each other could pair one's token with the other's server. Two fields: `target_channel: Channel`, and `servers: Vec<Server>`, which holds one `Server { instance, token, current_workspace }` for each server this machine is logged in to, at most one for an instance.

- **A login is whole in its `Server`.** `current_workspace` can't exist without a `token`, and neither without the instance they are for. Nothing of one entry is ever used with another.
- **`serverUrl` is required in every entry and always written**, Patr Cloud's included: `https://app.patr.cloud`, and `http://localhost:3001` in a debug build, whose Patr Cloud that is. The field is written with `Instance`'s `Display` and read with its `FromStr`, by a pair of functions in `storage.rs`, and not with `Instance`'s own serde, where a missing value is Patr Cloud: the runner's config relies on that, and the state file must not. So an entry without one is a file that can't be read, and "no server named means Patr Cloud" is only in `ServerContext::build`.
- **A file from before there were servers** has its one login at the top level (`token`, `currentWorkspace`) and no `servers`. That isn't read, so it is a logged-out file and its user logs in again.
- **To mutate:** clone `ctx.state`, change the entry that `server_mut(&instance)` gives, or `servers` itself as `login` and `logout` do, then `state.save()`. Don't build a fresh `AppState` (you'd drop `target_channel` and the other servers).
- **When `load()` fails**, `main` exits with why, since a state that can't be read doesn't say which server its commands talked to and a token given with `--token` would go to Patr Cloud. A command that names its server with `--server` or `PATR_SERVER` carries on with `Default`, which is how `login --server` writes a new one.

## Which server

One value says which Patr a command talks to: a `models` `Instance`, which is Patr Cloud or the address a self-hosted instance's dashboard is opened at, and which has the address of each service (`api()`, `dashboard()`, `registry()`). `--server <url>`/`PATR_SERVER` is parsed by its `FromStr`: a bare host is `https://`, a path is refused, a host is an IP address or a name of letters, digits, dots and hyphens, and Patr Cloud's own dashboard address is `Instance::Cloud`. clap takes the flag as a `String` and `LocalContext::new` parses it (`InvalidInput` for `--server`) into `ctx.server`, since clap quotes a value it refuses and an address may hold a password; `hide_env_values` keeps `PATR_SERVER` out of `--help`.

- **Order.** `ServerContext::build` works it out, into `ctx.instance`: the flag or the variable, then the only server this machine is logged in to, then Patr Cloud when it is logged in to none. Logged in to several, it is `ServerRequired`, which names them: none of them is a default, and no command picks one. `AuthContext` and `WorkspaceContext` sit on a `ServerContext`, so that is the only server a command that calls the API talks to.
- **A command with only a `LocalContext` has no `ctx.instance`**, so it can't talk to a server. `upgrade`, `uninstall`, `runner run` and `runner service …` are those, and being logged in to several servers doesn't get in their way. A command that talks to a server without needing a login runs with a `ServerContext`: `login`, `logout` and `runner setup reconnect`. `runner current` and `runner deployments` without `--runner` act with the token of the runner set up on this host, so they run with a `LocalContext` and their server is the one in that runner's config, whatever this machine is logged in to; a `--server` that names another one is refused (`runner::check_runner_instance`), since the token belongs to that server and is never sent to another.
- **A server over `http://` that isn't on this machine is warned of** in `LocalContext::new`, when the flag names it or it is the only server this machine is logged in to. An address typed at `login`'s question is passed on as the flag, so it is warned of too.
- **A login is only used with its own server.** A command takes its token and its current workspace from `ctx.state.server(&ctx.instance)` and from no other entry. Without one it needs `--token`, and is `NotLoggedIn` otherwise (`ctx.not_logged_in()?`), which names the server and says where this machine is logged in. The commands that save a workspace (`workspace switch`, `workspace create --switch`, `workspace delete`) write it into that entry alone, and `switch` and `--switch` are `NotLoggedIn` without it, whatever `--token` they were given. `runner setup reconnect` goes on as it does without a login, and says where this machine is logged in.
- **Nothing takes an address from anywhere else.** A printed image path, `docker login` and the lookup in Docker's auth config use `ctx.instance.registry()`, and the page `login` opens is on the dashboard of the instance it logs in to. The Patr registry is that host and no other: `deployment create` reads it in `--registry` and at the start of `--image`, its messages name it, and `apply` reads it at the start of an `image`. On a self-hosted instance `registry.patr.cloud` is a registry like any other.
- **A self-hosted instance is asked what it is first.** `ctx.check_server()` sends `GET /info` (`GetApiEnvironment`, with no token) and goes on only for `DeploymentType::SelfHosted`; anything else is `InvalidInput` for `--server`. Patr Cloud isn't asked. It catches a mistyped address and doesn't say whose server it is. `login` does it before the token is asked for or sent, and `runner setup new` and `reconnect` before anything is created or written, whether the flag named the instance or it is the one this machine is logged in to. `new` runs with a `WorkspaceContext`, so its read of the workspace comes before the check.
- **`login`** is to the server `--server` names. Without the flag, `login::execute` asks on a terminal whether that is Patr Cloud or a self-hosted Patr, and for the address of the second (see "Guided questions"); where it can't ask, it is Patr Cloud, whatever this machine is logged in to. Either way it hands the server on as the flag, so the command's `ctx.instance` is always the one it was given. It adds the entry of that server or takes the place of it, and leaves the others. **`logout`** removes the entry of `ctx.instance` and nothing else, so it needs `--server` when there are several, and for a server without an entry it says so. `login`, `logout`, `info` and `runner current` name the instance when it isn't Patr Cloud; Patr Cloud's text is what it was before there was a flag.

## Errors

Single `AppError` enum (`error.rs`), returned from every `execute`. API errors convert via `From<ApiErrorResponse>`, a prompt via `From<InquireError>`: one that is cancelled (Esc, Ctrl-C) is `Aborted`, and one that can't be shown is `Prompt`. There is a `From<ReqwestError>` too (`NetworkError`), but nothing produces one: `make_request` hands a request that didn't go through back as an `ApiError` with `internalServerError`, and `upgrade` wraps its own in `RunnerError`. `main` serializes errors through the requested `OutputType` and exits non-zero — **don't print errors yourself, just return them.** Don't prepend "Error:" (callers add it). The framework raises `MissingInput`, `ConfirmationRequired`, `Aborted`, `Prompt`, `NotFound`, `NotLoggedIn`, `ServerRequired`, `NoWorkspace` (which names the instance's dashboard) and `InvalidInput`; for a bad value use `InvalidInput(…).for_flag("--flag")`. `NotLoggedIn` holds the server `--server` named, if it named one, and the servers this machine is logged in to, and `ServerRequired` those servers. Their texts say what to run, and name Patr Cloud as `Patr Cloud` and a self-hosted server by its address (`error::server_name`); where one tells how to give Patr Cloud to `--server`, that is `app.patr.cloud`. `logout` and `runner setup reconnect` say where this machine is logged in with the same sentence (`error::logged_in_to`). `AppError::RunnerError(String)` is the catch-all for what goes wrong on the host (systemd, docker, the runner's config file, `upgrade`'s downloads, extraction, binary swap). A wait that runs out of its `--timeout` is one too, for want of a better variant.

## API client

`utils::client::make_request` is the **only** way to hit the API — pass the instance to send to (`&ctx.instance`) and a typed `ApiRequest<E>` where `E: ApiEndpoint` (from `models`). It handles path/query encoding, the typed headers and deserialization. Nothing is injected: the caller sets `authorization` (`ctx.actor.token().clone()`) and `user_agent` (`constants::USER_AGENT`) in the request's headers. The one exception is a stream endpoint (`declare_stream_endpoint!`), which is a WebSocket: `make_stream_request` takes the same instance and typed `ApiRequest<E>` and hands back the server's messages as a stream. It wraps `common::utils::client::stream_request`, the runner's, which takes the base URL to connect to: the CLI gives it the same one `make_request` uses, so a stream goes where every other request does. It installs rustls' `aws-lc-rs` provider first, as the runner does, since both `ring` and `aws-lc-rs` are linked and a `wss://` connect panics without one. The reqwest client is a `OnceLock<Client>` — reuse it.

The base URL is the `api()` of the instance the command talks to (`https://api.patr.cloud`, or `{url}/api` on a self-hosted one). Every call site passes the instance, and nothing holds one globally: it is `ctx.instance`, which `ServerContext::build` works out (see "Which server"). A function with no context takes the instance as an argument. Anything else that needs an address reads it from the same value. The one `cfg!(debug_assertions)` branch here is in `make_request` and `make_stream_request`, where a debug build's Patr Cloud is `PATR_TEST_API_BASE_URL` when it was built with one; the local ports of a debug build are in `Instance` itself.

## TTY / systemd / self-lifecycle

- Prompts are `inquire`, through the framework wherever it has one (see "When it prompts"). `runner setup` has hand-written ones, since what it asks depends on the login and on the config already on the host: the new/reconnect choice, `reconnect`'s workspace, runner and token questions, and the Docker settings. Each has a flag and checks `ctx.interactable()`: given → not asked; interactable → asked as before; otherwise its default, or `MissingInput` naming its flag (`Input::new(None).require(…)`) when it has none.
- The Docker settings are flags of both `runner setup new` and `reconnect`, named after the config keys they set: `--docker-swarm-listen-addr` (`127.0.0.1:2377`), `--ingress-http-listen-port` (80), `--ingress-https-listen-port` (443), `--runner-exposure-type private|public-ip|public-dns` (`--exposure`, no default), `--ip-address` (repeatable, with `public-ip`) and `--dns-name` (with `public-dns`). `setup::prompt_settings` takes them as `SettingsFlags`. `--ip-address` or `--dns-name` with another exposure is `InvalidInput`. `reconnect` only reads them when it writes a fresh config; reconnecting the runner already configured keeps its settings. So `patr runner setup new NAME --exposure private` and `patr runner setup reconnect RUNNER -w WORKSPACE_ID --runner-token … --exposure private` run with no terminal, and `runner service install --start` (or `--no-start`) after them asks nothing either.
- Runner `service {install,uninstall,status}` share `run_systemctl` (strict; `sudo` when non-root) and `sudo_spawn_error`. `uninstall`'s `stop`/`disable` are deliberately lenient (not-running shouldn't fail); `daemon-reload` + unit removal stay strict. Always check `/run/systemd/system` exists first.
- `upgrade`/`uninstall` are gated off when built `--features package-managed` (Homebrew/distro builds) — the CLI refuses to touch its own install, no path-sniffing.
- A flag that takes a secret may also read an env var, and `--help` never prints its value: the `secret` kind and the context's `--token` set `hide_env_values` (`--token`/`PATR_TOKEN`, `--runner-token`/`PATR_RUNNER_TOKEN`). Files holding a token are opened with `.mode(0o600)` and also `set_permissions(0o600)`, since `mode` only applies when the file is created. An error never quotes what a flag was given when that may hold a secret: a `map` entry that isn't written as `KEY=VALUE` is left out of it, and named by its place when there are several (`entry 2 of 3`), and an `--env-secret` that isn't found is named by its variable (`deployment::resolve_env_secret`).
- `runner setup {new,reconnect}` writes `utils::runner_config_path()`, with the runner's SQLite beside it as `.db`. `new` needs a login. `reconnect` uses `--runner-token` if given (asked for when logged out); otherwise it regenerates the token (confirm, or `-y`). Reconnecting the runner already configured only swaps `apiToken`. Replacing another runner's config needs `-f`, which is the confirmation and asks nothing more, because the new runner reconciles the old one's deployments, volumes included, off the host. With `-f` it says on stderr which runner it replaces, by ID (`setup::takeover`, which is also the text of the refusal without it). Both ask every question before the call that creates or regenerates, so an aborted prompt changes nothing. Both write the instance the command talks to into the config as `serverUrl`, which is where the runner reads it from. A config on the host for another instance is another runner's, whatever its IDs, so it needs the same `-f`, and the refusal and the notice both say which instance it is set up for. A self-hosted instance has no tunnel, so `private` isn't on the list there and `--runner-exposure-type private` is `InvalidInput`.
- `runner current`, `runner deployments` (without `--runner`) and `reconnect --runner-token` call the API with the runner's own `patr_rn_…` token, which only reaches endpoints whose `client_type` lists `Runner`, within the runner's fixed permissions. A new call from them needs `Runner` added in `models`. `runner current` and `runner deployments` only send it to the instance in the runner's config, which is the one they talk to (see "Which server"); `reconnect` sends the token it was given to the instance the command talks to, which is the one it then writes into the config. `login` refuses a `patr_rn_` token before any request that would carry it, and a service account's `patr_sa_` one, which only goes with `--token`.

## Library > shell

When a crate exists for the job, use it: `sha2` (not `sha256sum`), `tar`+`flate2`/`zip` (not `tar`/`unzip`), `tempfile` (not hand-rolled temp), `self_replace` (not `mv`/`rm`), `reqwest` (not `curl`). Shell out only for OS-owned things (`systemctl`, `sudo`, `docker`). Pre-binary install logic lives in `assets/cli/install.sh`.

## Build metadata

CI bakes four vars via `build.rs` (`PATR_BUILD_{VERSION,CHANNEL,SHA,DATE}`) using `cargo:rustc-env`. Local `cargo build` leaves them unset → binary reports `<version>-dev`. `Channel::BUILD` is a compile-time const from `PATR_BUILD_CHANNEL` (falls back to `Alpha`).

## `patr apply` and the IaaC schema

A config file is a **top-level list** of resources (`models/src/iaac`), and the file is the
**source of truth** for everything it declares. Update routes take the whole object and rewrite
every field, so apply must send a complete object — anything the file omits would otherwise be
reverted. Concretely:

- The schema mirrors API optionality: required on the API ⇒ required in the file. Unknown keys
  and missing required fields are both hard parse errors (`deny_unknown_fields`), so a typo can
  never silently mean "leave it alone".
- **Machine type and volumes aren't in the schema.** On update, `apply` reads the deployment
  back with `GetDeploymentInfo` and carries both over verbatim. New fields that the file can't
  describe must do the same, or applying will wipe them.
- **The registry can't change after create** — `UpdateDeployment` has no `registry` field. Apply
  compares against the existing deployment and errors on mismatch.
- **A Patr image is one on the instance's own registry host** (`ctx.instance.registry()`:
  `registry.patr.cloud` on Patr Cloud, the instance's own on a self-hosted one), written as
  `patr registry url` prints it: `{host}/{workspace}/{repository}`. The parse in `models`
  doesn't know the instance, so `IaacDeploymentImage` is only a registry, a repository and a
  tag, and apply decides which it is. That path is what the registry serves
  (`/v2/{workspace_id}/{repo_name}`), but `container_registry_repository.name` is only the part
  *after* the workspace, so apply strips the workspace segment before looking the repository
  up. A leading segment that isn't a workspace UUID stays part of the name — names can contain
  slashes. The error for a registry change spells a Patr image on the same host. A host with
  no `.` and no port (a bare `localhost`) isn't recognised: the parse reads that first segment
  as a Docker Hub namespace.
- `--dry-run` resolves every reference (so unresolvable names still fail) but issues no
  create/update call.

## The skill

`skills/patr/` is an [Agent Skill](https://agentskills.io) that teaches a coding agent to drive the CLI. Users install that folder alone, from this repository: Claude Code through `.claude-plugin/marketplace.json`, and other harnesses through `npx skills`. What is in it ships to them as it is on `develop`.

- **It holds what `--help` can't say.** Installing, logging in and upgrading; the rules for running without a terminal; a worked command per task; the order of the steps and what goes wrong (`references/`). Flags stay in `--help`, which the skill tells the agent to read, so a new one needs no change here.
- **Any harness reads it.** The frontmatter is `name` and `description` alone, the description at most 1024 characters. Its files are named by their path from the skill's folder, and nothing in it names a tool that only one harness has.
- **`scripts/preflight.sh`** reports the CLI's state (installed, version, update, login, workspace) and prints only what needs acting on. It gives `-o json` before the command, since it has to run on a CLI older than this one to say that it is old. `KNOWN` in it is the CLI's command groups, which is how it tells a CLI that is newer than the skill.
- **A `patr` command anywhere in it has to parse**, in a code block or inline, so each one is written as it would be run (`patr deployment wait web --for running`), with a made-up name where a name goes.
- **Its evals aren't shipped**, so they are outside the folder, in `cli/tests/skill/evals/` (see "Verification").

## Verification

`cargo check -p cli`, `cargo clippy -p cli --no-deps` (per-package), `just bindings` after touching `models`. Clippy reports three known `large_enum_variant` warnings, on the subcommand enums `GlobalCommand`, `WorkspacedCommand` and `DeploymentCommand`; anything else is new.

**Tests: `just cli::test`.** The suite (`cli/tests/`) drives commands against a `wiremock` stub
API and asserts on the exact request bodies. Where a debug build has Patr Cloud's API is set at
compile time, so the recipe builds the tests with `PATR_TEST_API_BASE_URL` set — plain
`cargo test -p cli` will point them at a real API and fail. One fixed port means one shared
server, hence `--test-threads=1`, and one run of the suite on a machine at a time, another worktree's included. `setup::reset()` mounts `GET /workspace/{id}` for any ID at
the lowest priority, since every command that works on a workspace reads it first; a test that
mounts its own gets its own, and one that counts requests uses `setup::requests_past_workspace`.
The recipe sets `CONFIG_PATH` to a temp file, so a command that saves its state never writes the
repo's `config/cli.json`, and `setup::reset()` panics without it.

- **Layout.** The tests mirror `commands/`: a directory per group and a file per command
  (`tests/secret/update.rs`), with what the group shares in its `mod.rs` (its `Ids`, its fixtures
  and its mounts). A command gets a test of the exact request it sends, one for each thing of
  its own that it refuses, and, for a list, one that it reads every page. What every group needs
  is in `setup.rs`.
- **`setup.rs`.** `run` runs a command in the test's own process and hands back what it printed.
  `run_unattended` does the same under `-o json`, which is how a test of what a command refuses
  (`ConfirmationRequired`, `MissingInput`, `nothing to update`), or of a `login` without
  `--server`, keeps from stopping at a prompt when the suite is run from a terminal. `saved_state` reads what a command saved. `sole_body`
  is the body of the one request to a route, `routes` every request as `METHOD path`, and
  `assert_no_writes` fails on any request that changes something. `mount_pages` serves a list a
  page at a time and `pages_read` says which pages were asked for. `mount_resources_info`
  answers `GetResourcesInfo` from a closure. `uuid(n)` is an ID for a fixture.
- **A self-hosted instance** is the same stub: `setup::self_hosted()` is its address as an
  `Instance`, to give `--server` or to save in a state, and every request to it is under `/api`,
  which is how a test tells the two apart. `state` is logged in to Patr Cloud alone,
  `self_hosted_state` to the stub alone, and `state_on_both` to both, where the stub's login has
  a token of its own (`SELF_HOSTED_TOKEN`), so a test can tell which login a command used. `mount_self_hosted` mounts a
  `GET` there, `mount_server_info` the `/api/info` a new `--server` is asked, and `reset()`
  answers the read of a workspace on both. A command that reads or prints an address gets a
  test there. `tests/info/server.rs` holds what every command does with `--server` and the
  saved logins, and how the state file is read. A debug build reads `http://localhost:3001` as Patr Cloud, not `app.patr.cloud`,
  so a test that goes back to Patr Cloud gives `Instance::Cloud.dashboard()`.
- **On a terminal.** A command run in the test's process never prompts, so the questions are
  tested by running the binary on a pseudo-terminal (`tests/terminal.rs`, over `expectrl`):
  `Terminal::run(state, argv)`, then `sees("? Name")` to wait for a question, `answers("web")`
  or `presses(Key::Down)`, and `ends()` for what was shown last. Always `sees` a question before
  answering it, with text that only that question shows (`? Tag`, not `Tag`, when a list has a
  `Tag: …` row): a key sent between two questions is lost. The terminal is 240 columns wide, so
  a long question isn't wrapped, and has a home directory of its own. These tests end in
  `_on_a_terminal`.
- **Streams.** wiremock can't serve a websocket, so what listens on the stub API's port is
  `tests/stream.rs`: it answers a request that opens one itself, and hands every other request
  to wiremock, which is on a port of its own. `stream::script(messages, End::Closed)` says what
  the next stream is sent and how it ends (`End::Lost` drops the connection), and
  `stream::opened()` is the path, the query and the token each one was opened with. What a
  stream prints is never handed back by `run`, so these run the binary with `setup::run_binary`
  and read its stdout.
- **The skill.** `tests/skill/mod.rs` holds `skills/patr` to the CLI: every `patr` command it shows parses, and `preflight.sh` lists every command group. `tests/skill/evals/` isn't part of the suite: its cases run the skill in real Claude Code sessions (`claude plugin eval`), each one a prompt, what a good result is, and graders. `evals/run.sh <model>` stages a copy of the skill with the cases and runs them. A run is sandboxed, with no network and a home directory of its own, and finds stand-ins in place of `patr`, `curl`, `sudo` and `brew` (`stubs/`); the stand-in `patr` has the real CLI check its arguments. These are billed sessions that are started by hand, on a small model and a large one once the skill changes, and never in CI. Some prompts never name Patr, on purpose.
- **Not tested.** What acts on the host and not on the API: `upgrade`, `uninstall`,
  `runner run`, `runner service`, `registry login`, and `registry build` and `push` past the
  point where they run `docker`.

`sanitise`'s unit tests are in `utils/mod.rs`, outside that suite; the recipe runs them first, with `cargo test -p cli --lib`. CI runs the recipe on every pull request (`cli-tests` in `.github/workflows/test.yml`), so it runs both.

The tests build debug, so the release side of a `cfg!(debug_assertions)` branch (`AppState`'s config paths, the base URL in `client::make_request`, `Instance::Cloud`'s addresses in `models`) never runs in them. Check it by hand. Never pass the recipe `--release`: a release build doesn't read `PATR_TEST_API_BASE_URL`, so the commands would call `api.patr.cloud`.
