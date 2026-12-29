import useApiEnvironmentQuery, { useRegistryHost } from "./api-environment";
import usePermissionsQuery from "./permissions";
import useResourcesInfoQuery from "./resources";
import useWorkspacesQuery from "./workspaces";
import useUserPermissionsQuery from "./user-permissions";
import { useDeploymentsQuery, useDeploymentInfoQuery } from "./deployments";
import {
	useRunnersQuery,
	useRunnersInfiniteQuery,
	useRunnerInfoQuery,
	useRunnersListQuery,
	useRunnerDeploymentsQuery,
} from "./runners";
import { useWorkspaceInfoQuery } from "./workspace";
import { useRolesQuery, useAllRolesQuery, useRolePicker, useRoleInfoQuery, useRoleBindingsQuery } from "./roles";
import { useMembersQuery } from "./members";
import { useInvitesQuery, useUserInvitesQuery } from "./invitations";
import { useApiTokensQuery, useApiTokenInfoQuery } from "./api-tokens";
import { useOAuthGrantsQuery } from "./oauth-grants";
import {
	useContainerRegistriesQuery,
	useContainerRegistriesInfiniteQuery,
	useContainerRegistryInfoQuery,
	useContainerManifestsQuery,
	useContainerManifestDetailsQuery,
	useContainerExposedPortsQuery,
	useContainerRegistryUsageQuery,
	useContainerTagsInfiniteQuery,
	useContainerTagExistsQuery,
} from "./container-registry";
import { useDomainsQuery, useDomainInfoQuery } from "./domains";
import { useSecretsQuery, useSecretInfoQuery, useSecretDeploymentsQuery } from "./secrets";
import { useServiceAccountsQuery, useServiceAccountQuery } from "./service-accounts";
import { useManagedUrlsQuery } from "./managed-urls";
import { useRunnerMetricsQuery, useDeploymentMetricsQuery } from "./metrics";
import { useUserInfoQuery, useMfaSecretQuery } from "./user";
import { useApiVersionQuery } from "./version";

export {
	useApiEnvironmentQuery,
	useRegistryHost,
	useDeploymentsQuery,
	useDeploymentInfoQuery,
	useDeploymentMetricsQuery,
	useRunnersQuery,
	useRunnersInfiniteQuery,
	useRunnerInfoQuery,
	useRunnersListQuery,
	useRunnerDeploymentsQuery,
	useRunnerMetricsQuery,
	usePermissionsQuery,
	useResourcesInfoQuery,
	useUserPermissionsQuery,
	useWorkspacesQuery,
	useWorkspaceInfoQuery,
	useRolesQuery,
	useAllRolesQuery,
	useRolePicker,
	useRoleInfoQuery,
	useRoleBindingsQuery,
	useMembersQuery,
	useInvitesQuery,
	useUserInvitesQuery,
	useApiTokensQuery,
	useApiTokenInfoQuery,
	useOAuthGrantsQuery,
	useContainerRegistriesQuery,
	useContainerRegistriesInfiniteQuery,
	useContainerRegistryInfoQuery,
	useContainerManifestsQuery,
	useContainerManifestDetailsQuery,
	useContainerExposedPortsQuery,
	useContainerRegistryUsageQuery,
	useContainerTagsInfiniteQuery,
	useContainerTagExistsQuery,
	useDomainsQuery,
	useDomainInfoQuery,
	useSecretsQuery,
	useSecretInfoQuery,
	useSecretDeploymentsQuery,
	useServiceAccountsQuery,
	useServiceAccountQuery,
	useManagedUrlsQuery,
	useUserInfoQuery,
	useMfaSecretQuery,
	useApiVersionQuery,
};
