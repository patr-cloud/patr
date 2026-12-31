import useApiEnvironmentQuery, { useRegistryHost, useServerUrl } from "~/hooks/fetch/api-environment";
import usePermissionsQuery from "~/hooks/fetch/permissions";
import useResourcesInfoQuery from "~/hooks/fetch/resources";
import useWorkspacesQuery from "~/hooks/fetch/workspaces";
import useUserPermissionsQuery from "~/hooks/fetch/user-permissions";
import { useDeploymentsQuery, useDeploymentInfoQuery } from "~/hooks/fetch/deployments";
import {
	useRunnersQuery,
	useRunnersInfiniteQuery,
	useRunnerInfoQuery,
	useRunnersListQuery,
	useRunnerDeploymentsQuery,
} from "~/hooks/fetch/runners";
import { useWorkspaceInfoQuery } from "~/hooks/fetch/workspace";
import {
	useRolesQuery,
	useAllRolesQuery,
	useRolePicker,
	useRoleInfoQuery,
	useRoleBindingsQuery,
} from "~/hooks/fetch/roles";
import { useMembersQuery } from "~/hooks/fetch/members";
import { useInvitesQuery, useUserInvitesQuery } from "~/hooks/fetch/invitations";
import { useApiTokensQuery, useApiTokenInfoQuery } from "~/hooks/fetch/api-tokens";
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
} from "~/hooks/fetch/container-registry";
import { useDomainsQuery, useDomainInfoQuery } from "~/hooks/fetch/domains";
import { useSecretsQuery, useSecretInfoQuery, useSecretDeploymentsQuery } from "~/hooks/fetch/secrets";
import { useServiceAccountsQuery, useServiceAccountQuery } from "~/hooks/fetch/service-accounts";
import { useManagedUrlsQuery } from "~/hooks/fetch/managed-urls";
import { useRunnerMetricsQuery, useDeploymentMetricsQuery } from "~/hooks/fetch/metrics";
import { useUserInfoQuery, useMfaSecretQuery } from "~/hooks/fetch/user";
import { useApiVersionQuery } from "~/hooks/fetch/version";

export {
	useApiEnvironmentQuery,
	useRegistryHost,
	useServerUrl,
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
