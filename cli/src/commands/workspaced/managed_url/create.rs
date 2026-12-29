use inquire::{Text, validator::Validation};
use models::api::workspace::{domain::*, managed_url::*};

use super::{UrlType, UrlTypeArgs, UrlTypeInputs, UrlTypeVariant, ask_url_type};
use crate::prelude::*;

/// Create a new managed URL
///
/// On a terminal, what isn't given is asked for.
#[derive(Command)]
#[command(form = false)]
pub struct CreateManagedUrl {
	/// The sub-domain of the URL, or `@` for the domain itself
	#[tui(text)]
	pub sub_domain: String,
	/// The domain of the URL
	#[tui(search = WorkspaceDomain)]
	pub domain: Uuid,
	/// The path of the URL
	#[tui(text, default = "/".to_string())]
	pub path: String,
	/// What the URL does
	#[tui(group)]
	pub r#type: UrlType,
}

impl Command for CreateManagedUrl {
	type Context = WorkspaceContext;
	type Output = Output<CreateManagedURLResponse>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		let complete = inputs.sub_domain.get().is_some() &&
			inputs.domain.get().is_some() &&
			match inputs.r#type.variant.get() {
				Some(UrlTypeVariant::ProxyDeployment) => {
					inputs.r#type.deployment.get().is_some() && inputs.r#type.port.get().is_some()
				}
				Some(UrlTypeVariant::ProxyUrl | UrlTypeVariant::Redirect) => {
					inputs.r#type.url.get().is_some()
				}
				None => false,
			};

		if !ctx.interactable() || complete {
			return Ok(());
		}

		if inputs.sub_domain.get().is_none() {
			let sub_domain = Text::new("Sub-domain")
				.with_help_message("`@` for the domain itself")
				.with_validator(|given: &str| {
					Ok(if given.is_empty() {
						Validation::Invalid("Enter the sub-domain, or `@`".into())
					} else {
						Validation::Valid
					})
				})
				.prompt()?;

			inputs.sub_domain.set(sub_domain);
		}

		if inputs.domain.get().is_none() {
			crate::tui::search::<WorkspaceDomain>(ctx, &(), "Domain", &mut inputs.domain, false)
				.await?;
		}

		let Some(domain_id) = inputs.domain.get().copied() else {
			return Err(AppError::Aborted);
		};

		let domain = make_request(
			&ctx.instance,
			ApiRequest::<GetDomainInfoInWorkspaceRequest>::builder()
				.path(GetDomainInfoInWorkspacePath {
					workspace_id: ctx.workspace_id,
					domain_id,
				})
				.headers(GetDomainInfoInWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.workspace_domain
		.data;

		if !domain.is_verified {
			return Err(AppError::InvalidInput(format!(
				"the domain `{0}` isn't verified yet. `patr domain info {0}` shows the record to \
				 add, and `patr domain verify {0}` checks it",
				domain.name
			)));
		}

		if !inputs.path.is_given() {
			if !crate::tui::text("Path", &mut inputs.path)? {
				return Err(AppError::Aborted);
			}

			if inputs.path.get().is_none() {
				inputs.path.set("/".to_string());
			}
		}

		ask_url_type(ctx, &mut inputs.r#type).await
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			sub_domain,
			domain: domain_id,
			path,
			r#type: url_type,
		} = self;

		let path = format!("/{}", path.trim_start_matches('/'));

		let response = make_request(
			&ctx.instance,
			ApiRequest::<CreateManagedURLRequest>::builder()
				.path(CreateManagedURLPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(CreateManagedURLRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(CreateManagedURLRequest {
					sub_domain,
					domain_id,
					path,
					url_type: url_type.into(),
				})
				.build(),
		)
		.await?
		.body;

		let url = resources_info(ctx, [response.id.id])
			.await?
			.remove(&response.id.id)
			.map(|info| info.name)
			.unwrap_or_else(|| response.id.id.to_string());

		Ok(Output {
			text: format!("Managed URL `{url}` created with ID `{}`", response.id.id),
			json: response,
		})
	}
}
