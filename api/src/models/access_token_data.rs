use jsonwebtoken::{DecodingKey, Validation};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

use crate::{models::oauth::identity::IdentityClaims, prelude::*};

/// A struct representing the data that is stored inside the access token, which
/// will be encoded as a JWT. Remember, JWTs can be decoded on the client side,
/// so no sensitive data should be stored here.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccessTokenData {
	/// RFC7519:
	/// The "iss" (issuer) claim identifies the principal that issued the JWT.
	///
	/// I believe this means that the issuer is the server that issued the token
	/// (in this case, Patr API)?
	pub iss: String,
	/// RFC7519:
	/// The "sub" (subject) claim identifies the principal that is the subject
	/// of the JWT.  The claims in a JWT are normally statements about the
	/// subject.  The subject value MUST either be scoped to be locally unique
	/// in the context of the issuer or be globally unique.
	///
	/// I guess this is the user ID of the user. For user's specific login ID, we'll use the
	/// [`sid`][Self::sid] claim. OpenID Connect requires `sub` to identify the user rather than
	/// the credential, and relying parties key their local accounts on it
	pub sub: Uuid,
	/// OpenID Connect Core 1.0, section 2:
	/// The "sid" (session ID) claim identifies the session the token was
	/// issued against.
	///
	/// This is the login ID — the `user_login` row backing this token. It is what the
	/// authenticator looks up to resolve permissions and to check whether the session has been
	/// revoked. From the login ID we can extract everything else that is needed to know about the
	/// user or the session.
	pub sid: Uuid,
	/// RFC7519:
	/// The "aud" (audience) claim identifies the recipients that the JWT is
	/// intended for.  Each principal intended to process the JWT MUST identify
	/// itself with a value in the audience claim.  If the principal processing
	/// the claim does not identify itself with a value in the "aud" claim when
	/// this claim is present, then the JWT MUST be rejected.  In the general
	/// case, the "aud" value is an array of case-sensitive strings, each
	/// containing a StringOrURI value.  In the special case when the JWT has
	/// one audience, the "aud" value MAY be a single case-sensitive string
	/// containing a StringOrURI value.
	///
	/// I'm guessing this is the list of clients that are allowed to process
	/// this JWT. This would usually only be the Patr API, I'm guessing, but can
	/// be other clients as well if some other application tries to access Patr
	/// API using a OAuth client.
	pub aud: OneOrMore<String>,
	/// OpenID Connect Core 1.0, section 2:
	/// The "azp" (authorized party) claim is the party to which the token was
	/// issued.
	///
	/// This is the OAuth client's ID when the token was issued to an OAuth
	/// client, and the dashboard's address when it's a web dashboard session.
	pub azp: String,
	/// RFC8693:
	/// The value of the "scope" claim is a JSON string containing a
	/// space-separated list of scopes associated with the token.
	///
	/// These are the identity scopes granted to an OAuth client. A web
	/// dashboard session has none, so the claim is left out of its token.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub scope: String,
	/// RFC7519:
	/// The "exp" (expiration time) claim identifies the expiration time on or
	/// after which the JWT MUST NOT be accepted for processing.  The
	/// processing of the "exp" claim requires that the current date/time MUST
	/// be before the expiration date/time listed in the "exp" claim.
	/// Implementers MAY provide for some small leeway, usually no more than a
	/// few minutes, to account for clock skew.
	///
	/// This is the timestamp (in seconds) when the JWT has expired.
	#[serde(with = "datetime_as_seconds")]
	pub exp: OffsetDateTime,
	/// RFC7519:
	/// The "nbf" (not before) claim identifies the time before which the JWT
	/// MUST NOT be accepted for processing.  The processing of the "nbf" claim
	/// requires that the current date/time MUST be after or equal to the
	/// not-before date/time listed in the "nbf" claim.  Implementers MAY
	/// provide for some small leeway, usually no more than a few minutes, to
	/// account for clock skew.
	///
	/// Any JWT received before this timestamp (in seconds) should be rejected.
	#[serde(with = "datetime_as_seconds")]
	pub nbf: OffsetDateTime,
	/// RFC7519:
	/// The "iat" (issued at) claim identifies the time at which the JWT was
	/// issued.  This claim can be used to determine the age of the JWT.
	///
	/// This is just a timestamp of when the JWT was created.
	#[serde(with = "datetime_as_seconds")]
	pub iat: OffsetDateTime,
	/// RFC7519:
	/// The "jti" (JWT ID) claim provides a unique identifier for the JWT. The
	/// identifier value MUST be assigned in a manner that ensures that there is
	/// a negligible probability that the same value will be accidentally
	/// assigned to a different data object; if the application uses multiple
	/// issuers, collisions MUST be prevented among values produced by different
	/// issuers as well.  The "jti" claim can be used to prevent the JWT from
	/// being replayed.
	///
	/// This can perhaps be a UUID v1, and any JWT with an old jti can be
	/// rejected.
	pub jti: Uuid,
}

impl AccessTokenData {
	/// The validity of a refresh token. After this time, the refresh token will
	/// be considered expired, and the client should handle this by logging out
	/// the user, or attempting to login again.
	pub const REFRESH_TOKEN_VALIDITY: Duration = Duration::days(30);

	/// Decode `token` as one of our access tokens, checking only its signature, and fails if
	/// `token` isn't a JWT signed wtih `jwt_secret`. The claims (iss, aud, jti, nbf, exp) are
	/// checked by the caller on every request.
	pub fn decode(token: &str, jwt_secret: &str) -> Result<Self, jsonwebtoken::errors::Error> {
		jsonwebtoken::decode::<AccessTokenData>(
			token,
			&DecodingKey::from_secret(jwt_secret.as_ref())?,
			&{
				let mut validation = Validation::default();

				// Checked by the caller on every request, since a cached login
				// outlives any one of its access tokens
				validation.validate_exp = false;
				validation.validate_nbf = false;
				validation.validate_aud = false;

				validation
			},
		)
		.inspect_err(|err| trace!("Token is not a JWT: {err}"))
		.map(|data| data.claims)
	}
}

/// A struct representing the data that is stored inside an OIDC id token: a
/// statement about a login, for the client that asked for it, and not a
/// credential. The names of its claims are OIDC's, so they aren't renamed to
/// `camelCase`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdTokenData {
	/// The issuer.
	pub iss: String,
	/// The client. An access token's audience is the API instead.
	pub aud: String,
	/// When this token expires.
	#[serde(with = "datetime_as_seconds")]
	pub exp: OffsetDateTime,
	/// When it was issued.
	#[serde(with = "datetime_as_seconds")]
	pub iat: OffsetDateTime,
	/// When the web login that approved the grant authenticated.
	#[serde(with = "datetime_as_seconds")]
	pub auth_time: OffsetDateTime,
	/// The client's `nonce`, echoed back.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub nonce: Option<String>,
	/// The left half of the access token's SHA-256, base64url-encoded (OIDC
	/// Core section 3.1.3.6).
	pub at_hash: String,
	/// `sub` and whatever the scopes allow, the same as `/userinfo` returns.
	#[serde(flatten)]
	pub identity: IdentityClaims,
}

/// A module to help serialize and deserialize `OffsetDateTime` as seconds
pub(crate) mod datetime_as_seconds {
	use serde::{Deserialize, Deserializer, Serializer, de::Error};
	use time::OffsetDateTime;

	/// Serialize an `OffsetDateTime` as seconds
	pub fn serialize<S>(value: &OffsetDateTime, serializer: S) -> Result<S::Ok, S::Error>
	where
		S: Serializer,
	{
		serializer.serialize_i64(value.unix_timestamp())
	}

	/// Deserialize an `OffsetDateTime` from seconds
	pub fn deserialize<'de, D>(deserializer: D) -> Result<OffsetDateTime, D::Error>
	where
		D: Deserializer<'de>,
	{
		OffsetDateTime::from_unix_timestamp(i64::deserialize(deserializer)?).map_err(Error::custom)
	}
}
