use clap::Subcommand;
use models::api::workspace::deployment::deploy_history::*;

use crate::prelude::*;

/// Delete an image from the history of a deployment
mod delete;
/// List the images a deployment ran before
mod list;

pub use self::{delete::DeleteDeployHistoryArgs, list::ListDeployHistoryArgs};

/// Commands for the images a deployment ran before
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum HistoryCommand {
	/// List the images a deployment ran before
	#[command(alias = "ls")]
	List(ListDeployHistoryArgs),
	/// Delete an image from the history of a deployment
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteDeployHistoryArgs),
}

/// Execute a deploy history command
pub async fn execute(
	command: HistoryCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	match command {
		HistoryCommand::List(args) => args.run(global_args, state).await,
		HistoryCommand::Delete(args) => args.run(global_args, state).await,
	}
}

impl Searchable for DeploymentDeployHistory {
	type Context = WorkspaceContext;
	type Id = String;
	type Scope = Uuid;

	const KIND: &'static str = "deployed image";

	async fn page(
		ctx: &Self::Context,
		scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			&ctx.instance,
			ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
				.path(ListDeploymentDeployHistoryPath {
					workspace_id: ctx.workspace_id,
					deployment_id: *scope,
				})
				.headers(ListDeploymentDeployHistoryRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: DeploymentDeployHistorySearchParams {
						image_digest: (!query.is_empty()).then(|| query.to_string()),
						..Default::default()
					},
					sort: Default::default(),
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					page,
					additional_query: (),
				})
				.build(),
		)
		.await?;

		Ok(Page {
			total: response.headers.total_count.0,
			items: response
				.body
				.deploys
				.into_iter()
				.map(|deploy| (deploy.image_digest.clone(), deploy))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.image_digest
	}

	fn label(&self) -> String {
		format!("{} (deployed {})", self.image_digest, self.created)
	}
}
