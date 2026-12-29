use models::{api::workspace::domain::*, iaac::*, utils::BearerToken};

use crate::prelude::*;

/// Apply an IaaC domain resource — registering the domain on the workspace.
pub async fn apply(
	instance: &Instance,
	workspace_id: Uuid,
	token: BearerToken,
	dry_run: bool,
	IaacDomain { id, name }: IaacDomain,
) -> Result<(), AppError> {
	let name = name.resolve_value()?;

	let domains = make_request(
		instance,
		ApiRequest::<ListDomainsInWorkspaceRequest>::builder()
			.path(ListDomainsInWorkspacePath { workspace_id })
			.headers(ListDomainsInWorkspaceRequestHeaders {
				authorization: token.clone(),
				user_agent: constants::USER_AGENT,
			})
			.query(ListResourceQuery {
				search: WorkspaceDomainSearchParams {
					name: Some(name.clone()),
					..Default::default()
				},
				sort: Default::default(),
				count: ListResourceQuery::DEFAULT_PAGE_SIZE,
				page: 0,
				additional_query: (),
			})
			.build(),
	)
	.await?
	.body
	.domains;

	// Filter for exact match (case-insensitive) locally
	let domain_id = domains
		.into_iter()
		.find(|d| d.name.eq_ignore_ascii_case(&name))
		.map(|d| d.id);

	// If an ID is provided, specifically use that. Otherwise, use the found
	// domain ID by name.
	if let Some(domain_id) = id.or(domain_id) {
		eprintln!("Domain `{name}` with ID `{domain_id}` already exists");
		eprintln!(
			"Note: Domains cannot be updated once created. To modify a domain, delete and recreate it."
		);

		return Ok(());
	} else {
		// If no ID is provided and no domain is found by name, create a new domain.
		if dry_run {
			eprintln!("Would create new domain `{name}`");
			return Ok(());
		}

		eprintln!("Creating new domain `{name}`");

		let response = make_request(
			instance,
			ApiRequest::<AddDomainToWorkspaceRequest>::builder()
				.path(AddDomainToWorkspacePath { workspace_id })
				.headers(AddDomainToWorkspaceRequestHeaders {
					authorization: token.clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(AddDomainToWorkspaceRequest {
					domain: name.clone(),
				})
				.build(),
		)
		.await?;

		eprintln!("Domain `{name}` created with ID `{}`", response.body.id.id);

		// Domains are always externally-nameservered now (domain unification), so
		// they need a verification record added at the user's DNS provider. The
		// API stores the name in lowercase, and the domain commands only find it
		// by that.
		let name = name.to_lowercase();
		eprintln!(
			"To verify this domain, you need to add the verification record to your DNS provider."
		);
		eprintln!(
			"Run `patr domain info {name}` for the record to add, then `patr domain verify {name}` \
			 to check it."
		);
	}

	Ok(())
}
