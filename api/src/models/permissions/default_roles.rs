use models::rbac::{
	BillingPermission,
	ContainerRegistryRepositoryPermission,
	DeploymentPermission,
	DomainPermission,
	ManagedURLPermission,
	Permission,
	RunnerPermission,
	SecretPermission,
	ServiceAccountPermission,
};

/// A role that a workspace is created with
pub struct DefaultRole {
	/// The name of the role
	pub name: &'static str,
	/// What the role is for
	pub description: &'static str,
	/// The permissions that the role grants
	pub permissions: Vec<Permission>,
}

/// The roles that every workspace is created with
pub fn default_workspace_roles() -> Vec<DefaultRole> {
	use Permission::*;

	let mut roles = Vec::new();

	let view_deployment = vec![Deployment(DeploymentPermission::View)];
	let edit_deployment = {
		let mut p = view_deployment.clone();
		p.extend([
			Deployment(DeploymentPermission::Edit),
			Deployment(DeploymentPermission::Start),
			Deployment(DeploymentPermission::Stop),
		]);
		p
	};
	let admin_deployment = {
		let mut p = edit_deployment.clone();
		p.extend([
			Deployment(DeploymentPermission::Create),
			Deployment(DeploymentPermission::Delete),
		]);
		p
	};
	roles.push(DefaultRole {
		name: "Deployment: Viewer",
		description: "Default role: read-only access to deployments.",
		permissions: view_deployment,
	});
	roles.push(DefaultRole {
		name: "Deployment: Editor",
		description: "Default role: edit, start, and stop deployments.",
		permissions: edit_deployment,
	});
	roles.push(DefaultRole {
		name: "Deployment: Admin",
		description: "Default role: full control over deployments, including create and delete.",
		permissions: admin_deployment,
	});

	let view_secret = vec![Secret(SecretPermission::View)];
	let edit_secret = {
		let mut p = view_secret.clone();
		p.extend([
			Secret(SecretPermission::Create),
			Secret(SecretPermission::Edit),
		]);
		p
	};
	let admin_secret = {
		let mut p = edit_secret.clone();
		p.push(Secret(SecretPermission::Delete));
		p
	};
	roles.push(DefaultRole {
		name: "Secret: Viewer",
		description: "Default role: read-only access to secrets.",
		permissions: view_secret,
	});
	roles.push(DefaultRole {
		name: "Secret: Editor",
		description: "Default role: create and edit secrets.",
		permissions: edit_secret,
	});
	roles.push(DefaultRole {
		name: "Secret: Admin",
		description: "Default role: full control over secrets, including delete.",
		permissions: admin_secret,
	});

	let view_managed_url = vec![ManagedURL(ManagedURLPermission::View)];
	let edit_managed_url = {
		let mut p = view_managed_url.clone();
		p.extend([
			ManagedURL(ManagedURLPermission::Add),
			ManagedURL(ManagedURLPermission::Edit),
			ManagedURL(ManagedURLPermission::Verify),
		]);
		p
	};
	let admin_managed_url = {
		let mut p = edit_managed_url.clone();
		p.push(ManagedURL(ManagedURLPermission::Delete));
		p
	};
	roles.push(DefaultRole {
		name: "Managed URL: Viewer",
		description: "Default role: read-only access to managed URLs.",
		permissions: view_managed_url,
	});
	roles.push(DefaultRole {
		name: "Managed URL: Editor",
		description: "Default role: add and edit managed URLs.",
		permissions: edit_managed_url,
	});
	roles.push(DefaultRole {
		name: "Managed URL: Admin",
		description: "Default role: full control over managed URLs, including delete.",
		permissions: admin_managed_url,
	});

	let view_domain = vec![Domain(DomainPermission::View)];
	let edit_domain = {
		let mut p = view_domain.clone();
		p.extend([
			Domain(DomainPermission::Add),
			Domain(DomainPermission::Verify),
		]);
		p
	};
	let admin_domain = {
		let mut p = edit_domain.clone();
		p.push(Domain(DomainPermission::Delete));
		p
	};
	roles.push(DefaultRole {
		name: "Domain: Viewer",
		description: "Default role: read-only access to domains.",
		permissions: view_domain,
	});
	roles.push(DefaultRole {
		name: "Domain: Editor",
		description: "Default role: add and verify domains.",
		permissions: edit_domain,
	});
	roles.push(DefaultRole {
		name: "Domain: Admin",
		description: "Default role: full control over domains, including delete.",
		permissions: admin_domain,
	});

	let view_runner = vec![Runner(RunnerPermission::View)];
	let edit_runner = {
		let mut p = view_runner.clone();
		p.extend([
			Runner(RunnerPermission::Create),
			Runner(RunnerPermission::Edit),
			Runner(RunnerPermission::RegenerateToken),
		]);
		p
	};
	let admin_runner = {
		let mut p = edit_runner.clone();
		p.push(Runner(RunnerPermission::Delete));
		p
	};
	roles.push(DefaultRole {
		name: "Runner: Viewer",
		description: "Default role: read-only access to runners.",
		permissions: view_runner,
	});
	roles.push(DefaultRole {
		name: "Runner: Editor",
		description: "Default role: create, edit, and regenerate tokens on runners.",
		permissions: edit_runner,
	});
	roles.push(DefaultRole {
		name: "Runner: Admin",
		description: "Default role: full control over runners, including delete.",
		permissions: admin_runner,
	});

	let view_service_account = vec![ServiceAccount(ServiceAccountPermission::View)];
	let edit_service_account = {
		let mut p = view_service_account.clone();
		p.extend([
			ServiceAccount(ServiceAccountPermission::Create),
			ServiceAccount(ServiceAccountPermission::Edit),
			ServiceAccount(ServiceAccountPermission::RegenerateToken),
		]);
		p
	};
	let admin_service_account = {
		let mut p = edit_service_account.clone();
		p.push(ServiceAccount(ServiceAccountPermission::Delete));
		p
	};
	roles.push(DefaultRole {
		name: "Service Account: Viewer",
		description: "Default role: read-only access to service accounts.",
		permissions: view_service_account,
	});
	roles.push(DefaultRole {
		name: "Service Account: Editor",
		description: "Default role: create, edit, and regenerate tokens on service accounts.",
		permissions: edit_service_account,
	});
	roles.push(DefaultRole {
		name: "Service Account: Admin",
		description: "Default role: full control over service accounts, including delete.",
		permissions: admin_service_account,
	});

	let view_registry = vec![ContainerRegistryRepository(
		ContainerRegistryRepositoryPermission::View,
	)];
	let pull_registry = {
		let mut p = view_registry.clone();
		p.push(ContainerRegistryRepository(
			ContainerRegistryRepositoryPermission::Pull,
		));
		p
	};
	let edit_registry = {
		let mut p = pull_registry.clone();
		p.extend([
			ContainerRegistryRepository(ContainerRegistryRepositoryPermission::Edit),
			ContainerRegistryRepository(ContainerRegistryRepositoryPermission::Push),
		]);
		p
	};
	let admin_registry = {
		let mut p = edit_registry.clone();
		p.extend([
			ContainerRegistryRepository(ContainerRegistryRepositoryPermission::Create),
			ContainerRegistryRepository(ContainerRegistryRepositoryPermission::Delete),
			ContainerRegistryRepository(ContainerRegistryRepositoryPermission::DeleteManifest),
		]);
		p
	};
	roles.push(DefaultRole {
		name: "Container Registry: Viewer",
		description: "Default role: read-only access to container registry repositories.",
		permissions: view_registry,
	});
	roles.push(DefaultRole {
		name: "Container Registry: Pull",
		description: "Default role: read and pull container registry repositories.",
		permissions: pull_registry,
	});
	roles.push(DefaultRole {
		name: "Container Registry: Editor",
		description: "Default role: pull, push to, and edit container registry repositories.",
		permissions: edit_registry,
	});
	roles.push(DefaultRole {
		name: "Container Registry: Admin",
		description: "Default role: full control over container registry repositories, including create and delete.",
		permissions: admin_registry,
	});

	let view_billing = vec![Billing(BillingPermission::View)];
	let edit_billing = vec![
		Billing(BillingPermission::View),
		Billing(BillingPermission::Edit),
		Billing(BillingPermission::MakePayment),
	];
	let admin_billing = edit_billing.clone();
	roles.push(DefaultRole {
		name: "Billing: Viewer",
		description: "Default role: read-only access to billing.",
		permissions: view_billing,
	});
	roles.push(DefaultRole {
		name: "Billing: Editor",
		description: "Default role: edit billing details and make payments.",
		permissions: edit_billing,
	});
	roles.push(DefaultRole {
		name: "Billing: Admin",
		description: "Default role: full control over billing.",
		permissions: admin_billing,
	});

	let view_workspace = vec![ViewRoles];
	let edit_workspace = vec![ViewRoles, ModifyRoles];
	let admin_workspace = vec![ViewRoles, ModifyRoles, EditWorkspace];
	roles.push(DefaultRole {
		name: "Workspace: Viewer",
		description: "Default role: view workspace roles.",
		permissions: view_workspace,
	});
	roles.push(DefaultRole {
		name: "Workspace: Editor",
		description: "Default role: view and modify workspace roles.",
		permissions: edit_workspace,
	});
	roles.push(DefaultRole {
		name: "Workspace: Admin",
		description: "Default role: full workspace control, including role and workspace settings management.",
		permissions: admin_workspace,
	});

	roles
}
