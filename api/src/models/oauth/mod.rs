/// The identity scopes this provider issues. They gate what `/userinfo` and
/// the id token disclose, not what the access token can do.
pub const SUPPORTED_SCOPES: [&str; 4] = ["openid", "profile", "email", "offline_access"];
