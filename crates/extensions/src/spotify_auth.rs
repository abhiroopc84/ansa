//! Host-side Spotify OAuth configuration and token/profile parsing.
//!
//! Spotify's extension UI and search logic live in the WebAssembly plugin
//! package. This module only holds the reviewed host capability helpers used
//! by ansa's browser login, vault token storage and remote token exchange.

use serde_json::Value;

use crate::templates::{percent_encode, truncate_chars};

/// Default loopback redirect URI for desktop OAuth.
pub const DEFAULT_SPOTIFY_REDIRECT_URI: &str = "http://127.0.0.1:8888/callback";
/// Minimal scopes used by the built-in Spotify login (profile label only).
pub const SPOTIFY_LOGIN_SCOPES: &str = "user-read-private user-read-email";

/// Successful Authorization Code + PKCE token response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpotifyAuthTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: u64,
    pub scope: Option<String>,
}

fn non_empty_env(key: &str) -> bool {
    std::env::var(key)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

/// True when both Spotify client credentials are present in the environment.
pub fn credentials_available() -> bool {
    login_client_id().is_some() && non_empty_env("ANSA_SPOTIFY_CLIENT_SECRET")
}

/// Public OAuth client id from `ANSA_SPOTIFY_CLIENT_ID`.
pub fn login_client_id() -> Option<String> {
    let value = std::env::var("ANSA_SPOTIFY_CLIENT_ID").ok()?;
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Loopback redirect URI from `ANSA_SPOTIFY_REDIRECT_URI`, or the default.
pub fn login_redirect_uri() -> String {
    std::env::var("ANSA_SPOTIFY_REDIRECT_URI")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_SPOTIFY_REDIRECT_URI.to_owned())
}

/// True when a Spotify OAuth client id is configured.
pub fn login_configured() -> bool {
    login_client_id().is_some()
}

/// Builds the Spotify authorization URL for Authorization Code + PKCE.
pub fn spotify_authorize_url(
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    code_challenge: &str,
) -> String {
    format!(
        "https://accounts.spotify.com/authorize?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge_method=S256&code_challenge={}",
        percent_encode(client_id),
        percent_encode(redirect_uri),
        percent_encode(SPOTIFY_LOGIN_SCOPES),
        percent_encode(state),
        percent_encode(code_challenge),
    )
}

fn valid_bearer_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= 1024 && token.bytes().all(|byte| byte.is_ascii_graphic())
}

/// Parses an Authorization Code + PKCE (or refresh) token response.
pub fn parse_spotify_auth_tokens(body: &str) -> Result<SpotifyAuthTokens, String> {
    if body.len() > 64 * 1024 {
        return Err("Spotify token response was too large.".to_owned());
    }
    let value: Value = serde_json::from_str(body)
        .map_err(|_| "Spotify returned an unreadable token response.".to_owned())?;
    if let Some(error) = value
        .get("error_description")
        .or_else(|| value.get("error"))
        .and_then(Value::as_str)
    {
        return Err(format!(
            "Spotify token request failed: {}",
            truncate_chars(error, 160)
        ));
    }
    let access_token = value
        .get("access_token")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !valid_bearer_token(access_token) {
        return Err("Spotify did not return a usable access token.".to_owned());
    }
    let refresh_token = value
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|token| valid_bearer_token(token))
        .map(ToOwned::to_owned);
    let expires_in = value
        .get("expires_in")
        .and_then(Value::as_u64)
        .filter(|seconds| (1..=86_400).contains(seconds))
        .unwrap_or(3600);
    let scope = value
        .get("scope")
        .and_then(Value::as_str)
        .map(|scope| truncate_chars(scope.trim(), 512))
        .filter(|scope| !scope.is_empty());
    Ok(SpotifyAuthTokens {
        access_token: access_token.to_owned(),
        refresh_token,
        expires_in,
        scope,
    })
}

/// Extracts an access token from a Spotify token response.
pub fn parse_spotify_token(body: &str) -> Result<String, String> {
    parse_spotify_auth_tokens(body).map(|tokens| tokens.access_token)
}

/// Extracts a bounded display name from Spotify's `/v1/me` response.
pub fn parse_spotify_profile(body: &str) -> Result<Option<String>, String> {
    if body.len() > 64 * 1024 {
        return Err("Spotify profile response was too large and was ignored.".to_owned());
    }
    let value: Value = serde_json::from_str(body)
        .map_err(|_| "Spotify returned an unreadable profile response.".to_owned())?;
    if let Some(message) = value
        .get("error")
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
    {
        return Err(format!("Spotify profile: {}", truncate_chars(message, 160)));
    }
    let display_name = value
        .get("display_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| truncate_chars(name, 64));
    Ok(display_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_token_responses_and_errors() {
        assert_eq!(
            parse_spotify_token(
                r#"{"access_token":"abc123","token_type":"Bearer","expires_in":3600}"#
            )
            .unwrap(),
            "abc123"
        );
        assert!(
            parse_spotify_token(
                r#"{"error":"invalid_client","error_description":"Invalid client secret"}"#
            )
            .unwrap_err()
            .contains("Invalid client secret")
        );
        assert!(parse_spotify_token("{}").is_err());
        assert!(parse_spotify_token("not json").is_err());
        assert!(
            parse_spotify_token(&format!(r#"{{"access_token":"{}"}}"#, "a".repeat(2000))).is_err()
        );
    }

    #[test]
    fn oauth_helpers_build_authorize_url_and_parse_tokens() {
        let url = spotify_authorize_url(
            "client-123",
            DEFAULT_SPOTIFY_REDIRECT_URI,
            "state_abc",
            "challenge_xyz",
        );
        assert!(url.starts_with("https://accounts.spotify.com/authorize?"));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("client_id=client-123"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A8888%2Fcallback"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("code_challenge=challenge_xyz"));
        assert!(url.contains("scope=user-read-private%20user-read-email"));
        let tokens = parse_spotify_auth_tokens(
            r#"{"access_token":"access-1","refresh_token":"refresh-1","expires_in":3600,"scope":"user-read-private"}"#,
        )
        .unwrap();
        assert_eq!(tokens.access_token, "access-1");
        assert_eq!(tokens.refresh_token.as_deref(), Some("refresh-1"));
        assert_eq!(tokens.expires_in, 3600);
        assert_eq!(tokens.scope.as_deref(), Some("user-read-private"));
        assert_eq!(
            parse_spotify_profile(r#"{"display_name":"  Ada  "}"#).unwrap(),
            Some("Ada".to_owned())
        );
        assert_eq!(parse_spotify_profile("{}").unwrap(), None);
    }
}
