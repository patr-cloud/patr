use std::{
	collections::BTreeMap,
	fmt::{self, Display, Formatter},
};

use inquire::Select;
use models::api::workspace::{
	ResourceInfo,
	container_registry::ContainerRepository,
	deployment::Deployment,
	domain::WorkspaceDomain,
	rbac::{role::*, user::RoleBindingGrant},
	runner::Runner,
	secret::Secret,
};

use super::managed_url::NamedManagedUrl;
use crate::{prelude::*, tui::Input};

/// The types of resource `--on` takes by name or ID, as an error lists them
const RESOURCE_TYPES: &str = "deployment, runner, repository, secret, domain or managed-url";

/// What a type of resource is written as, both in `--on` and in a binding
/// that is printed. `--on` puts a `/` between it and the name, and a printed
/// binding a space
fn resource_type_name(resource_type: ResourceType) -> &'static str {
	match resource_type {
		ResourceType::Workspace => "workspace",
		ResourceType::Project => "project",
		ResourceType::Runner => "runner",
		ResourceType::Deployment => "deployment",
		ResourceType::ContainerRegistryRepository => "repository",
		ResourceType::Secret => "secret",
		ResourceType::Domain => "domain",
		ResourceType::ManagedURL => "managed-url",
		ResourceType::Role => "role",
		ResourceType::ServiceAccount => "service-account",
	}
}

/// Finds the resource a role is granted on or revoked from, which is what
/// `--on` was given. It is `workspace` for the whole workspace, a resource
/// written as its type and its name or ID with a `/` between them, such as
/// `deployment/web`, or the ID of a resource on its own. A managed URL has no
/// name, so it is written with the URL it serves, as in
/// `managed-url/app.example.com/path`: only the first `/` comes before the
/// name.
pub async fn resolve_binding_resource(
	ctx: &WorkspaceContext,
	given: &str,
) -> Result<Uuid, AppError> {
	if given == "workspace" {
		return Ok(ctx.workspace_id);
	}

	let Some((resource_type, name)) = given.split_once('/') else {
		return given.parse::<Uuid>().map_err(|_| {
			AppError::InvalidInput(format!(
				"`{given}` isn't `workspace`, a resource written as TYPE/NAME, or the ID of a \
				 resource. TYPE is one of {RESOURCE_TYPES}"
			))
			.for_flag("--on")
		});
	};

	let resource_id = match resource_type {
		"deployment" => crate::tui::resolve::<Deployment>(ctx, &(), name).await,
		"runner" => crate::tui::resolve::<Runner>(ctx, &(), name).await,
		"repository" => crate::tui::resolve::<ContainerRepository>(ctx, &(), name).await,
		"secret" => crate::tui::resolve::<Secret>(ctx, &(), name).await,
		"domain" => crate::tui::resolve::<WorkspaceDomain>(ctx, &(), name).await,
		"managed-url" => crate::tui::resolve::<NamedManagedUrl>(ctx, &(), name).await,
		_ => Err(AppError::InvalidInput(format!(
			"`{resource_type}` isn't a type of resource. Use one of {RESOURCE_TYPES}"
		))),
	};

	resource_id.map_err(|error| error.for_flag("--on"))
}

/// What a role can be granted on, as the question that asks for it lists
/// them
#[derive(Clone, Copy)]
enum BindingScope {
	/// Every resource in the workspace
	Workspace,
	/// One deployment
	Deployment,
	/// One runner
	Runner,
	/// One repository of the container registry
	Repository,
	/// One secret
	Secret,
	/// One domain
	Domain,
	/// One managed URL
	ManagedUrl,
}

impl Display for BindingScope {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::Workspace => "The whole workspace",
			Self::Deployment => "A deployment",
			Self::Runner => "A runner",
			Self::Repository => "A repository",
			Self::Secret => "A secret",
			Self::Domain => "A domain",
			Self::ManagedUrl => "A managed URL",
		})
	}
}

/// Asks what a role is granted on or revoked from, with `question`: the
/// whole workspace, or a type of resource and then one of that type, picked
/// from the workspace's. It hands back what `--on` takes for it. A type the
/// workspace has none of goes back to the question with that said.
pub async fn ask_binding_resource(
	ctx: &WorkspaceContext,
	question: &str,
) -> Result<String, AppError> {
	let mut help = None::<String>;

	loop {
		let mut select = Select::new(
			question,
			vec![
				BindingScope::Workspace,
				BindingScope::Deployment,
				BindingScope::Runner,
				BindingScope::Repository,
				BindingScope::Secret,
				BindingScope::Domain,
				BindingScope::ManagedUrl,
			],
		)
		.without_filtering();
		if let Some(help) = &help {
			select = select.with_help_message(help);
		}

		let mut resource = Input::new(None);
		let picked = match select.prompt()? {
			BindingScope::Workspace => return Ok("workspace".to_string()),
			BindingScope::Deployment => {
				crate::tui::search::<Deployment>(ctx, &(), "Deployment", &mut resource, true).await
			}
			BindingScope::Runner => {
				crate::tui::search::<Runner>(ctx, &(), "Runner", &mut resource, true).await
			}
			BindingScope::Repository => {
				crate::tui::search::<ContainerRepository>(
					ctx,
					&(),
					"Repository",
					&mut resource,
					true,
				)
				.await
			}
			BindingScope::Secret => {
				crate::tui::search::<Secret>(ctx, &(), "Secret", &mut resource, true).await
			}
			BindingScope::Domain => {
				crate::tui::search::<WorkspaceDomain>(ctx, &(), "Domain", &mut resource, true).await
			}
			BindingScope::ManagedUrl => {
				crate::tui::search::<NamedManagedUrl>(ctx, &(), "Managed URL", &mut resource, true)
					.await
			}
		};

		help = match picked {
			Ok(_) => None,
			Err(AppError::InvalidInput(message)) => Some(message),
			Err(error) => return Err(error),
		};

		if let Some(resource_id) = resource.into_value() {
			return Ok(resource_id.to_string());
		}
	}
}

/// A binding on the list that the one to revoke is picked from
struct BindingChoice {
	/// The binding
	binding: RoleBindingGrant,
	/// What it is listed as, such as `Editor on deployment web`
	shown: String,
}

impl Display for BindingChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(&self.shown)
	}
}

/// Asks which of the `bindings` that a member or a service account holds to
/// revoke, on a list of them as they are printed, which typing narrows down
pub async fn pick_binding(
	ctx: &WorkspaceContext,
	bindings: Vec<RoleBindingGrant>,
) -> Result<RoleBindingGrant, AppError> {
	let roles = role_names(ctx).await?;
	let resources = resource_names(ctx, bindings.iter().map(|binding| binding.resource_id)).await?;

	let choices = bindings
		.into_iter()
		.map(|binding| BindingChoice {
			shown: binding_text(&binding, &roles, &resources),
			binding,
		})
		.collect();

	Ok(Select::new("Role to revoke", choices).prompt()?.binding)
}

/// Gets the name of every role in the workspace, by its ID, to print bindings
/// with. Without the permission to view roles there are none, and a binding
/// is printed with the ID of its role.
pub async fn role_names(ctx: &WorkspaceContext) -> Result<BTreeMap<Uuid, String>, AppError> {
	let mut roles = BTreeMap::new();
	let mut start = 0;

	loop {
		let response = match make_request(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListAllRolesRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					page: start / ListResourceQuery::DEFAULT_PAGE_SIZE,
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					search: Default::default(),
					sort: Default::default(),
					additional_query: (),
				})
				.build(),
		)
		.await
		.map_err(AppError::from)
		{
			Ok(response) => response,
			Err(AppError::ApiError {
				error: ErrorType::Unauthorized,
				..
			}) => return Ok(roles),
			Err(err) => return Err(err),
		};

		start += response.body.roles.len();
		roles.extend(
			response
				.body
				.roles
				.into_iter()
				.map(|WithId { id, data }| (id, data.name)),
		);

		if start >= response.headers.total_count.0 {
			break;
		}
	}

	Ok(roles)
}

/// Gets what each of the resources is printed as in a binding, by its ID:
/// `workspace` for the workspace itself, and its type and name for any other,
/// such as `deployment web` or `managed-url app.example.com/path`. A resource
/// that isn't in the workspace any more is left out, and a binding on it is
/// printed with the ID alone.
pub async fn resource_names(
	ctx: &WorkspaceContext,
	resource_ids: impl IntoIterator<Item = Uuid>,
) -> Result<BTreeMap<Uuid, String>, AppError> {
	let mut resources = BTreeMap::from([(ctx.workspace_id, "workspace".to_string())]);

	let resource_ids = resource_ids
		.into_iter()
		.filter(|resource_id| *resource_id != ctx.workspace_id);

	for (id, info) in resources_info(ctx, resource_ids).await? {
		let ResourceInfo {
			name,
			resource_type,
		} = info;

		resources.insert(
			id,
			match resource_type {
				ResourceType::Workspace => "workspace".to_string(),
				resource_type => format!("{} {name}", resource_type_name(resource_type)),
			},
		);
	}

	Ok(resources)
}

/// What a resource is printed as in a binding, from the names
/// [`resource_names`] got
pub fn resource_text(resource_id: Uuid, resources: &BTreeMap<Uuid, String>) -> String {
	resources
		.get(&resource_id)
		.cloned()
		.unwrap_or_else(|| format!("resource ID `{resource_id}`"))
}

/// What a binding is printed as, such as `Editor on deployment web`, from the
/// names [`role_names`] and [`resource_names`] got
pub fn binding_text(
	binding: &RoleBindingGrant,
	roles: &BTreeMap<Uuid, String>,
	resources: &BTreeMap<Uuid, String>,
) -> String {
	let RoleBindingGrant {
		role_id,
		resource_id,
	} = binding;

	format!(
		"{} on {}",
		roles
			.get(role_id)
			.cloned()
			.unwrap_or_else(|| format!("role ID `{role_id}`")),
		resource_text(*resource_id, resources)
	)
}
