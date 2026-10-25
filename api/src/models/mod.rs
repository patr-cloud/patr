/// Contains the structs that will be encoded in the JWTs of the access token
/// and the id token.
pub mod access_token_data;
/// Contains the logic to perform IP lookups and the struct that represents the
/// data returned from the IPInfo API.
pub mod ip_lookup;
/// Patr's own OAuth 2.1 / OpenID Connect provider.
pub mod oauth;
/// Contains all the functions to extract all the permissions for a specific
/// login ID, regardless of if it's from an API token, a web dashboard session,
/// or an OAuth session.
pub mod permissions;
/// Contains the rate limiting logic using Redis sorted sets with the sliding
/// window log algorithm.
pub mod rate_limiter;
/// Contains all the structs that will be stored in Redis
pub mod redis;
