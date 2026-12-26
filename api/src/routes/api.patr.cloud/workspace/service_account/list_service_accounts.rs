use axum::http::StatusCode;
use models::{api::workspace::service_account::*, prelude::*};

use crate::prelude::*;

pub async fn list_service_accounts(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: ListServiceAccountsPath { workspace_id },
				query:
					ListResourceQueryProcessed {
						sort: _sort_order,
						search:
							ServiceAccountSearchParams {
								name: name_filter,
								description: description_filter,
							},
						q,
						count,
						page,
						additional_query: (),
					},
				headers:
					ListServiceAccountsRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body: ListServiceAccountsRequestProcessed,
			},
		database,
		redis: _,
		client_ip: _,
		actor_data,
		state: _,
	}: AuthenticatedAppRequest<'_, ListServiceAccountsRequest>,
) -> Result<AppResponse<ListServiceAccountsRequest>, ErrorType> {
	info!("Listing service accounts in workspace `{}`", workspace_id);

	let mut total_count = 0;
	let service_accounts = query!(
		r#"
		SELECT
			service_account.id,
			service_account.name,
			service_account.description,
			COUNT(*) OVER() AS "total_count!"
		FROM
			service_account
		INNER JOIN
			RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID($2, $3) AS resource
		ON
			service_account.id = resource.id
		WHERE
			service_account.workspace_id = $1 AND
			service_account.deleted IS NULL AND
			($4::TEXT IS NULL OR service_account.name ILIKE $4) AND
			($5::TEXT IS NULL OR service_account.description ILIKE $5) AND
			(
				$6::TEXT IS NULL OR
				service_account.name ILIKE $6 OR
				service_account.description ILIKE $6
			)
		ORDER BY
			resource.created DESC
		LIMIT $7
		OFFSET $8;
		"#,
		workspace_id,
		actor_data.login_id,
		Permission::ServiceAccount(ServiceAccountPermission::View) as _,
		name_filter.as_deref().map(utils::contains_pattern),
		description_filter.as_deref().map(utils::contains_pattern),
		q.as_deref().map(utils::contains_pattern),
		count as i32,
		(count * page) as i32,
	)
	.fetch_all(&mut **database)
	.await?
	.into_iter()
	.map(|row| {
		total_count = row.total_count;
		WithId::new(
			row.id,
			ServiceAccount {
				name: row.name,
				description: row.description,
			},
		)
	})
	.collect();

	if page != 0 && total_count == 0 {
		return Err(ErrorType::PageOutOfBounds);
	}

	AppResponse::builder()
		.body(ListServiceAccountsResponse { service_accounts })
		.headers(ListServiceAccountsResponseHeaders {
			total_count: TotalCountHeader(total_count as _),
		})
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
