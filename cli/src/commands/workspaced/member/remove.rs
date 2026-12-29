use models::api::workspace::rbac::user::*;

use crate::prelude::*;

/// Remove a member from the workspace
#[derive(Command)]
#[command(form = false)]
pub struct RemoveMember {
	/// The email or user ID of the member to remove
	#[tui(text, positional)]
	pub member: String,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for RemoveMember {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if ctx.interactable() && inputs.member.get().is_none() {
			inputs
				.member
				.set(super::pick_member(ctx, false).await?.user.data.email);
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { member: given, yes } = self;

		let member = super::list_members(ctx)
			.await?
			.into_iter()
			.find(|member| {
				member.user.email.eq_ignore_ascii_case(&given) ||
					member.user.id.to_string() == given
			})
			.ok_or_else(|| AppError::NotFound {
				kind: "member".to_string(),
				name: given,
			})?;
		let user_id = member.user.id;

		ctx.confirm(
			&format!(
				"Are you sure you want to remove the member `{}` from the workspace `{}`?",
				member.user.email, ctx.workspace_name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<RemoveUserFromWorkspaceRequest>::builder()
				.path(RemoveUserFromWorkspacePath {
					workspace_id: ctx.workspace_id,
					user_id,
				})
				.query(RemoveUserFromWorkspaceQuery {
					cancel_invites: false,
				})
				.headers(RemoveUserFromWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!(
				"Removed member `{}` from the workspace successfully",
				member.user.email
			),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
