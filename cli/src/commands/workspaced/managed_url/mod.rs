use std::{
	collections::BTreeMap,
	fmt::{self, Display, Formatter},
};

use clap::Subcommand;
use inquire::{Select, Text, validator::Validation};
use models::api::workspace::{ResourceInfo, deployment::*, managed_url::*};

pub use self::{
	create::CreateManagedUrlArgs,
	delete::DeleteManagedUrlArgs,
	info::ManagedUrlInfoArgs,
	list::ListManagedUrlsArgs,
	update::UpdateManagedUrlArgs,
	verify::VerifyManagedUrlArgs,
};
use crate::prelude::*;

/// Create a new managed URL
mod create;
/// Delete a managed URL
mod delete;
/// Print info about a managed URL
mod info;
/// List all managed URLs in the workspace
mod list;
/// Change the path of a managed URL or what it does
mod update;
/// Verify the configuration of a managed URL
mod verify;

/// All managed URL related commands
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum ManagedUrlCommand {
	/// The commands that can be executed on managed URLs
	#[command(subcommand, name = "managed-url", alias = "url")]
	ManagedUrlAction(ManagedUrlActionCommand),
	/// List all managed URLs in the workspace
	#[command(name = "managed-urls")]
	ListManagedUrls(ListManagedUrlsArgs),
}

/// The actions that can be performed on a managed URL
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum ManagedUrlActionCommand {
	/// List all managed URLs in the workspace
	#[command(alias = "ls")]
	List(ListManagedUrlsArgs),
	/// Create a new managed URL
	#[command(alias = "new", alias = "add")]
	Create(CreateManagedUrlArgs),
	/// Print info about a managed URL
	#[command(alias = "get", alias = "show")]
	Info(ManagedUrlInfoArgs),
	/// Change the path of a managed URL, what it does, or both
	#[command(alias = "edit")]
	Update(UpdateManagedUrlArgs),
	/// Verify the configuration of a managed URL
	Verify(VerifyManagedUrlArgs),
	/// Delete a managed URL
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteManagedUrlArgs),
}

/// Dispatch a managed URL subcommand to its handler.
pub async fn execute(
	command: ManagedUrlCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use ManagedUrlActionCommand::*;

	match command {
		ManagedUrlCommand::ManagedUrlAction(List(args)) |
		ManagedUrlCommand::ListManagedUrls(args) => args.run(global_args, state).await,
		ManagedUrlCommand::ManagedUrlAction(Create(args)) => args.run(global_args, state).await,
		ManagedUrlCommand::ManagedUrlAction(Info(args)) => args.run(global_args, state).await,
		ManagedUrlCommand::ManagedUrlAction(Update(args)) => args.run(global_args, state).await,
		ManagedUrlCommand::ManagedUrlAction(Verify(args)) => args.run(global_args, state).await,
		ManagedUrlCommand::ManagedUrlAction(Delete(args)) => args.run(global_args, state).await,
	}
}

/// What a managed URL does with a request
#[derive(TuiGroup)]
pub enum UrlType {
	/// Send requests to a deployment
	ProxyDeployment {
		/// The deployment to send requests to
		#[tui(search = Deployment)]
		deployment: Uuid,
		/// The port of the deployment to send requests to
		#[tui(number)]
		port: u16,
	},
	/// Send requests to another URL
	ProxyUrl {
		/// The URL to send requests to
		#[tui(text)]
		url: String,
		/// The other URL is HTTP only
		#[tui(flag)]
		http_only: bool,
	},
	/// Redirect requests to another URL
	Redirect {
		/// The URL to redirect requests to
		#[tui(text)]
		url: String,
		/// Redirect permanently
		#[tui(flag)]
		permanent_redirect: bool,
		/// The other URL is HTTP only
		#[tui(flag)]
		http_only: bool,
	},
}

impl Display for UrlTypeVariant {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::ProxyDeployment => "Send requests to a deployment",
			Self::ProxyUrl => "Send requests to another URL",
			Self::Redirect => "Redirect to another URL",
		})
	}
}

/// Asks for the URL that a managed URL sends or redirects requests to
fn ask_url() -> Result<String, AppError> {
	Ok(Text::new("URL")
		.with_validator(|given: &str| {
			Ok(if given.is_empty() {
				Validation::Invalid("Enter the URL".into())
			} else {
				Validation::Valid
			})
		})
		.prompt()?)
}

/// Asks what a managed URL does: which of the three, unless `--type` says,
/// and then what that one takes that wasn't given. The deployment is picked
/// from the workspace's, and its port from the ones it exposes.
async fn ask_url_type(ctx: &WorkspaceContext, inputs: &mut UrlTypeInputs) -> Result<(), AppError> {
	let variant = match inputs.variant.get().copied() {
		Some(variant) => variant,
		None => {
			let variant = Select::new(
				"What should it do?",
				vec![
					UrlTypeVariant::ProxyDeployment,
					UrlTypeVariant::ProxyUrl,
					UrlTypeVariant::Redirect,
				],
			)
			.without_filtering()
			.prompt()?;

			inputs.variant.set(variant);

			variant
		}
	};

	match variant {
		UrlTypeVariant::ProxyDeployment => {
			if inputs.deployment.get().is_none() {
				crate::tui::search::<Deployment>(
					ctx,
					&(),
					"Deployment",
					&mut inputs.deployment,
					false,
				)
				.await?;
			}

			let Some(deployment_id) = inputs.deployment.get().copied() else {
				return Err(AppError::Aborted);
			};

			if inputs.port.get().is_none() {
				let GetDeploymentInfoResponse {
					deployment,
					running_details,
				} = make_request(
					ApiRequest::<GetDeploymentInfoRequest>::builder()
						.path(GetDeploymentInfoPath {
							workspace_id: ctx.workspace_id,
							deployment_id,
						})
						.headers(GetDeploymentInfoRequestHeaders {
							authorization: ctx.actor.token().clone(),
							user_agent: constants::USER_AGENT,
						})
						.build(),
				)
				.await?
				.body;

				if running_details.ports.is_empty() {
					return Err(AppError::InvalidInput(format!(
						"the deployment `{0}` exposes no port to send requests to. Expose one \
						 with `patr deployment update {0} --port PORT:http`",
						deployment.name
					)));
				}

				inputs.port.set(
					Select::new(
						"Port",
						running_details
							.ports
							.keys()
							.map(StringifiedU16::value)
							.collect(),
					)
					.without_filtering()
					.prompt()?,
				);
			}
		}
		UrlTypeVariant::ProxyUrl => {
			if inputs.url.get().is_none() {
				inputs.url.set(ask_url()?);
			}

			if !inputs.http_only.is_given() {
				inputs.http_only.set(ctx.ask("Is it HTTP only?", false)?);
			}
		}
		UrlTypeVariant::Redirect => {
			if inputs.url.get().is_none() {
				inputs.url.set(ask_url()?);
			}

			if !inputs.permanent_redirect.is_given() {
				inputs
					.permanent_redirect
					.set(ctx.ask("Redirect permanently?", false)?);
			}

			if !inputs.http_only.is_given() {
				inputs.http_only.set(ctx.ask("Is it HTTP only?", false)?);
			}
		}
	}

	Ok(())
}

impl From<UrlType> for ManagedUrlType {
	fn from(url_type: UrlType) -> Self {
		match url_type {
			UrlType::ProxyDeployment { deployment, port } => Self::ProxyDeployment {
				deployment_id: deployment,
				port,
			},
			UrlType::ProxyUrl { url, http_only } => Self::ProxyUrl { url, http_only },
			UrlType::Redirect {
				url,
				permanent_redirect,
				http_only,
			} => Self::Redirect {
				url,
				permanent_redirect,
				http_only,
			},
		}
	}
}

/// What a managed URL does with a request, such as `proxy to deployment
/// web:8080`, with the name of its deployment from `deployments`
fn type_text(url_type: &ManagedUrlType, deployments: &BTreeMap<Uuid, ResourceInfo>) -> String {
	match url_type {
		ManagedUrlType::ProxyDeployment {
			deployment_id,
			port,
		} => format!(
			"proxy to deployment {}:{port}",
			deployments
				.get(deployment_id)
				.map(|deployment| deployment.name.clone())
				.unwrap_or_else(|| deployment_id.to_string())
		),
		ManagedUrlType::ProxyUrl { url, http_only } => format!(
			"proxy to {url}{}",
			if *http_only { " (HTTP only)" } else { "" }
		),
		ManagedUrlType::Redirect {
			url,
			permanent_redirect,
			http_only,
		} => format!(
			"redirect to {url}{}{}",
			if *permanent_redirect {
				" (permanent)"
			} else {
				""
			},
			if *http_only { " (HTTP only)" } else { "" }
		),
	}
}

/// A managed URL with the URL it serves, which is what it is named by
pub struct NamedManagedUrl {
	/// The URL it serves, as `app.example.com/path`
	pub url: String,
	/// The managed URL
	pub managed_url: ManagedUrl,
}

/// Names each of the managed URLs by the URL it serves, which the API gives
/// as its name, with one request for them all
async fn name_managed_urls(
	ctx: &WorkspaceContext,
	urls: Vec<WithId<ManagedUrl>>,
) -> Result<Vec<(Uuid, NamedManagedUrl)>, AppError> {
	let mut names = resources_info(ctx, urls.iter().map(|url| url.id)).await?;

	Ok(urls
		.into_iter()
		.map(|WithId { id, data }| {
			(
				id,
				NamedManagedUrl {
					url: names
						.remove(&id)
						.map(|info| info.name)
						.unwrap_or_else(|| id.to_string()),
					managed_url: data,
				},
			)
		})
		.collect())
}

/// Gets a managed URL, with the URL it serves
async fn get_managed_url(
	ctx: &WorkspaceContext,
	managed_url_id: Uuid,
) -> Result<NamedManagedUrl, AppError> {
	let managed_url = make_request(
		ApiRequest::<GetManagedURLInfoRequest>::builder()
			.path(GetManagedURLInfoPath {
				workspace_id: ctx.workspace_id,
				managed_url_id,
			})
			.headers(GetManagedURLInfoRequestHeaders {
				authorization: ctx.actor.token().clone(),
				user_agent: constants::USER_AGENT,
			})
			.build(),
	)
	.await?
	.body
	.managed_url;

	name_managed_urls(ctx, vec![managed_url])
		.await?
		.pop()
		.map(|(_, managed_url)| managed_url)
		.ok_or_else(|| AppError::NotFound {
			kind: "managed URL".to_string(),
			name: managed_url_id.to_string(),
		})
}

/// Lists one page of the managed URLs in the workspace that match `search`,
/// with how many there are across every page
async fn list_page(
	ctx: &WorkspaceContext,
	search: ManagedUrlSearchParams,
	page: usize,
) -> Result<(Vec<WithId<ManagedUrl>>, usize), AppError> {
	let response = make_request(
		ApiRequest::<ListManagedURLRequest>::builder()
			.path(ListManagedURLPath {
				workspace_id: ctx.workspace_id,
			})
			.headers(ListManagedURLRequestHeaders {
				authorization: ctx.actor.token().clone(),
				user_agent: constants::USER_AGENT,
			})
			.query(ListResourceQuery {
				search,
				sort: Default::default(),
				count: ListResourceQuery::DEFAULT_PAGE_SIZE,
				page,
				additional_query: (),
			})
			.build(),
	)
	.await?;

	Ok((response.body.urls, response.headers.total_count.0))
}

/// Lists every managed URL in the workspace that matches `search`, each with
/// its ID and the URL it serves. It takes a request per page, and one more
/// for the names of their domains.
async fn list_managed_urls(
	ctx: &WorkspaceContext,
	search: ManagedUrlSearchParams,
) -> Result<Vec<(Uuid, NamedManagedUrl)>, AppError> {
	let mut urls = vec![];

	loop {
		let (loaded, total) = list_page(
			ctx,
			search.clone(),
			urls.len() / ListResourceQuery::DEFAULT_PAGE_SIZE,
		)
		.await?;

		let last = loaded.is_empty();
		urls.extend(loaded);

		if last || urls.len() >= total {
			break;
		}
	}

	name_managed_urls(ctx, urls).await
}

impl Searchable for NamedManagedUrl {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "managed URL";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		if query.is_empty() {
			let (urls, total) = list_page(ctx, Default::default(), page).await?;

			return Ok(Page {
				items: name_managed_urls(ctx, urls).await?,
				total,
			});
		}

		if page > 0 {
			return Ok(Page {
				items: vec![],
				total: 0,
			});
		}

		let query = query.to_lowercase();
		let items = list_managed_urls(
			ctx,
			ManagedUrlSearchParams {
				path: query.split_once('/').map(|(_, path)| format!("/{path}")),
				..Default::default()
			},
		)
		.await?
		.into_iter()
		.filter(|(_, managed_url)| managed_url.url.contains(&query))
		.collect::<Vec<_>>();

		Ok(Page {
			total: items.len(),
			items,
		})
	}

	fn name(&self) -> &str {
		&self.url
	}
}
