//! Network worker for first-party extension remote actions.
//!
//! Every request runs on a spawned worker thread, never on Rune's render path.
//! GitHub uses `api.github.com` with an optional token from
//! `ANSA_GITHUB_TOKEN` or `gh auth token`. Spotify supports desktop
//! Authorization Code + PKCE login with a loopback callback listener; the
//! refresh/access token record is sealed in the shared OS credential vault
//! (`ansa-vault`) under `ansa-spotify-oauth`. Catalog search uses that user
//! token when present, or falls back to Client Credentials from
//! `ANSA_SPOTIFY_CLIENT_ID` / `ANSA_SPOTIFY_CLIENT_SECRET`. Bodies are bounded,
//! timeouts are short, and secrets are never logged.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ansa_extensions::{
    CatalogEntry, CatalogPackage, ExtensionResult, GithubLoad, MAX_CATALOG_BYTES,
    MAX_CATALOG_PACKAGE_BYTES, RemoteLoad, SpotifyAuthTokens, SpotifySearch, catalog_base_url,
    catalog_package_url, extension_catalog_url, github_api_url, github_empty_notice,
    parse_catalog_package, parse_extension_catalog, parse_github_response,
    parse_spotify_auth_tokens, parse_spotify_profile, parse_spotify_search, parse_spotify_token,
    spotify_authorize_url, spotify_login_client_id, spotify_login_redirect_uri, spotify_search_url,
};
use ansa_vault::{Vault, VaultError};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use zed_reqwest::blocking::{Client, Response};

const MAX_GITHUB_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_SPOTIFY_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_TOKEN_BODY_BYTES: usize = 64 * 1024;
const TOKEN_CACHE_TTL: Duration = Duration::from_secs(3000);
const GITHUB_TOKEN_CACHE_TTL: Duration = Duration::from_secs(300);
const SPOTIFY_VAULT_DIR: &str = "vault";
const SPOTIFY_LOGIN_ALIAS: &str = "ansa-spotify-oauth";
const SPOTIFY_TOKEN_URL: &str = "https://accounts.spotify.com/api/token";
const SPOTIFY_PROFILE_URL: &str = "https://api.spotify.com/v1/me";
const SPOTIFY_LOGIN_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_CALLBACK_REQUEST_BYTES: usize = 8 * 1024;
const MAX_STORED_LOGIN_BYTES: usize = 16 * 1024;

/// Result of one remote worker request, delivered back to the launcher thread.
#[derive(Debug)]
pub(crate) enum RemoteOutcome {
    Loaded {
        load: RemoteLoad,
        results: Vec<ExtensionResult>,
        notice: Option<String>,
    },
    Failed {
        message: String,
    },
}

fn failed(message: impl Into<String>) -> RemoteOutcome {
    RemoteOutcome::Failed {
        message: message.into(),
    }
}

fn client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(4))
        .timeout(Duration::from_secs(10))
        .user_agent("Ansa/0.2 extensions (local)")
        .build()
        .map_err(|error| format!("Could not create the network client: {error}"))
}

fn read_bounded(mut response: Response, limit: usize) -> Result<String, String> {
    let mut bytes = Vec::new();
    response
        .by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read the response: {error}"))?;
    if bytes.len() > limit {
        return Err("The server response was too large and was ignored.".to_owned());
    }
    String::from_utf8(bytes).map_err(|_| "The server returned an unreadable response.".to_owned())
}

fn friendly_error(context: &str, error: &zed_reqwest::Error) -> String {
    if error.is_timeout() {
        format!("{context}: request timed out")
    } else if error.is_connect() {
        format!("{context}: could not connect")
    } else {
        format!("{context}: {error}")
    }
}

/// Result of a completed Spotify OAuth login worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SpotifyLoginOutcome {
    Success { display_name: String },
    Failed { message: String },
}

#[derive(Debug, Clone)]
struct StoredSpotifyLogin {
    access_token: String,
    refresh_token: String,
    expires_at: u64,
    display_name: String,
    scope: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LoopbackRedirect {
    host: String,
    port: u16,
    path: String,
    uri: String,
}

/// A prepared login listener and PKCE challenge. The browser is opened on the
/// UI thread; callback waiting and token exchange run on a worker.
pub(crate) struct PreparedSpotifyLogin {
    client_id: String,
    redirect: LoopbackRedirect,
    listener: TcpListener,
    verifier: String,
    state: String,
    authorize_url: String,
}

impl PreparedSpotifyLogin {
    pub(crate) fn authorize_url(&self) -> &str {
        &self.authorize_url
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn spotify_vault_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(SPOTIFY_VAULT_DIR)
}

fn open_spotify_vault(data_dir: &Path, create: bool) -> Result<Option<Vault>, String> {
    let vault_dir = spotify_vault_dir(data_dir);
    if !create && !vault_dir.exists() {
        return Ok(None);
    }
    match Vault::open_existing(&vault_dir, false) {
        Ok(vault) => Ok(Some(vault)),
        Err(_) if create => Vault::open(&vault_dir)
            .map(Some)
            .map_err(|error| format!("Could not open the OS credential vault: {error}")),
        Err(error) => Err(format!("Could not open the OS credential vault: {error}")),
    }
}

fn load_spotify_login(data_dir: &Path) -> Result<Option<StoredSpotifyLogin>, String> {
    let Some(vault) = open_spotify_vault(data_dir, false)? else {
        return Ok(None);
    };
    let bytes = match vault.get_secret(SPOTIFY_LOGIN_ALIAS) {
        Ok(bytes) => bytes,
        Err(VaultError::SecretNotFound) => return Ok(None),
        Err(error) => {
            return Err(format!(
                "Could not read the Spotify login from the OS credential vault: {error}"
            ));
        }
    };
    if bytes.len() > MAX_STORED_LOGIN_BYTES {
        return Err("The stored Spotify login was too large and was ignored.".to_owned());
    }
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "The stored Spotify login was unreadable; log in again.".to_owned())?;
    let access_token = value
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .filter(|token| valid_token(token))
        .ok_or_else(|| {
            "The stored Spotify login has no usable access token; log in again.".to_owned()
        })?;
    let refresh_token = value
        .get("refresh_token")
        .and_then(serde_json::Value::as_str)
        .filter(|token| valid_token(token))
        .ok_or_else(|| {
            "The stored Spotify login has no usable refresh token; log in again.".to_owned()
        })?;
    let expires_at = value
        .get("expires_at")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| {
            "The stored Spotify login has no expiry timestamp; log in again.".to_owned()
        })?;
    let display_name = value
        .get("display_name")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| ansa_extensions::truncate_chars(name, 64))
        .unwrap_or_else(|| "Spotify account".to_owned());
    let scope = value
        .get("scope")
        .and_then(serde_json::Value::as_str)
        .map(|scope| ansa_extensions::truncate_chars(scope.trim(), 512))
        .filter(|scope| !scope.is_empty());
    Ok(Some(StoredSpotifyLogin {
        access_token: access_token.to_owned(),
        refresh_token: refresh_token.to_owned(),
        expires_at,
        display_name,
        scope,
    }))
}

fn save_spotify_login(data_dir: &Path, login: &StoredSpotifyLogin) -> Result<(), String> {
    let vault = open_spotify_vault(data_dir, true)?
        .ok_or_else(|| "Could not open the OS credential vault for Spotify login.".to_owned())?;
    let payload = serde_json::json!({
        "access_token": login.access_token,
        "refresh_token": login.refresh_token,
        "expires_at": login.expires_at,
        "display_name": login.display_name,
        "scope": login.scope,
    });
    vault
        .put_secret(SPOTIFY_LOGIN_ALIAS, payload.to_string().as_bytes())
        .map_err(|error| {
            format!("Could not store the Spotify login in the OS credential vault: {error}")
        })
}

fn delete_spotify_login(data_dir: &Path) -> Result<(), String> {
    let Some(vault) = open_spotify_vault(data_dir, false)? else {
        return Ok(());
    };
    match vault.delete_secret(SPOTIFY_LOGIN_ALIAS) {
        Ok(_) => Ok(()),
        Err(VaultError::SecretNotFound) => Ok(()),
        Err(error) => Err(format!(
            "Could not delete the Spotify login from the OS credential vault: {error}"
        )),
    }
}

/// Non-secret display label of a stored Spotify login, if one can be read.
pub(crate) fn spotify_session_label(data_dir: &Path) -> Option<String> {
    load_spotify_login(data_dir)
        .ok()
        .flatten()
        .map(|login| login.display_name)
}

/// Deletes the stored Spotify login from the OS credential vault.
pub(crate) fn spotify_logout(data_dir: &Path) -> Result<(), String> {
    delete_spotify_login(data_dir)
}

fn random_url_token(bytes: usize) -> Result<String, String> {
    let mut buffer = vec![0u8; bytes];
    getrandom::fill(&mut buffer)
        .map_err(|error| format!("Could not generate secure Spotify login state: {error}"))?;
    Ok(URL_SAFE_NO_PAD.encode(buffer))
}

fn pkce_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn parse_loopback_redirect(uri: &str) -> Result<LoopbackRedirect, String> {
    let uri = uri.trim();
    if uri.len() > 256 || !uri.starts_with("http://") {
        return Err(
            "Spotify redirect URI must be a loopback HTTP URL such as http://127.0.0.1:8888/callback."
                .to_owned(),
        );
    }
    let rest = &uri["http://".len()..];
    if rest.contains('?')
        || rest.contains('#')
        || rest
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(
            "Spotify redirect URI cannot contain a query, fragment or whitespace.".to_owned(),
        );
    }
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, format!("/{path}")),
        None => (rest, "/".to_owned()),
    };
    let (host, port) = authority.rsplit_once(':').ok_or_else(|| {
        "Spotify redirect URI must include an explicit loopback port, for example http://127.0.0.1:8888/callback."
            .to_owned()
    })?;
    if host != "127.0.0.1" {
        return Err(
            "Spotify login redirect URIs must use the explicit loopback IP 127.0.0.1 (localhost is not accepted by Spotify)."
                .to_owned(),
        );
    }
    let port: u16 = port
        .parse()
        .ok()
        .filter(|port| *port != 0)
        .ok_or_else(|| "Spotify redirect URI has an invalid port.".to_owned())?;
    if path.len() > 128 {
        return Err("Spotify redirect URI path is too long.".to_owned());
    }
    Ok(LoopbackRedirect {
        host: host.to_owned(),
        port,
        path,
        uri: uri.to_owned(),
    })
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                decoded.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let high = hex_value(bytes[index + 1]);
                let low = hex_value(bytes[index + 2]);
                if let (Some(high), Some(low)) = (high, low) {
                    decoded.push((high << 4) | low);
                    index += 3;
                } else {
                    decoded.push(b'%');
                    index += 1;
                }
            }
            byte => {
                decoded.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (candidate, value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(candidate) == key {
            return Some(percent_decode(value));
        }
    }
    None
}

#[derive(Debug, PartialEq, Eq)]
enum CallbackParse {
    Pending,
    Code(String),
    Failed(String),
}

fn evaluate_callback_request(
    request: &str,
    redirect: &LoopbackRedirect,
    expected_state: &str,
) -> CallbackParse {
    let Some(line) = request.lines().next() else {
        return CallbackParse::Pending;
    };
    let mut parts = line.split_whitespace();
    if parts.next() != Some("GET") {
        return CallbackParse::Pending;
    }
    let Some(target) = parts.next() else {
        return CallbackParse::Pending;
    };
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, query),
        None => (target, ""),
    };
    if path != redirect.path {
        return CallbackParse::Pending;
    }
    let code = query_param(query, "code");
    let error = query_param(query, "error");
    if code.is_none() && error.is_none() {
        return CallbackParse::Pending;
    }
    let state = query_param(query, "state").unwrap_or_default();
    if state != expected_state {
        return CallbackParse::Failed(
            "Spotify login callback did not match this login request. Try again.".to_owned(),
        );
    }
    if let Some(error) = error {
        let detail = query_param(query, "error_description")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(error);
        return CallbackParse::Failed(format!(
            "Spotify login failed: {}",
            ansa_extensions::truncate_chars(detail.trim(), 160)
        ));
    }
    if let Some(code) = code
        && !code.is_empty()
        && code.len() <= 4096
        && code.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return CallbackParse::Code(code);
    }
    CallbackParse::Pending
}

fn escape_html(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn callback_page(title: &str, message: &str) -> String {
    let title = escape_html(title);
    let message = escape_html(message);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#111214;color:#f4f4f5;font:16px/1.5 system-ui,-apple-system,Segoe UI,sans-serif}}.card{{max-width:460px;margin:24px;padding:28px;border:1px solid #34363b;border-radius:16px;background:#1b1d21}}h1{{margin:0 0 10px;font-size:22px}}p{{margin:0;color:#b6b9c0}}</style></head><body><main class=\"card\"><h1>{title}</h1><p>{message}</p></main></body></html>"
    )
}

fn send_callback_response(stream: &mut TcpStream, status: &str, body: &str) {
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn extract_callback_code(
    listener: &TcpListener,
    redirect: &LoopbackRedirect,
    expected_state: &str,
) -> Result<String, String> {
    let deadline = Instant::now() + SPOTIFY_LOGIN_TIMEOUT;
    loop {
        if Instant::now() >= deadline {
            return Err("Spotify login timed out after 3 minutes. Try again.".to_owned());
        }
        match listener.accept() {
            Ok((mut stream, _peer)) => {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buffer = vec![0u8; MAX_CALLBACK_REQUEST_BYTES + 1];
                let mut total = 0usize;
                loop {
                    if total >= buffer.len() {
                        break;
                    }
                    match stream.read(&mut buffer[total..]) {
                        Ok(0) => break,
                        Ok(read) => {
                            total += read;
                            if buffer[..total]
                                .windows(4)
                                .any(|window| window == b"\r\n\r\n")
                            {
                                break;
                            }
                        }
                        Err(error)
                            if matches!(
                                error.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                        {
                            break;
                        }
                        Err(_) => break,
                    }
                }
                let request =
                    String::from_utf8_lossy(&buffer[..total.min(MAX_CALLBACK_REQUEST_BYTES)]);
                match evaluate_callback_request(&request, redirect, expected_state) {
                    CallbackParse::Pending => {
                        let body = callback_page(
                            "Waiting for Spotify login",
                            "Complete the Spotify login in this browser tab. ansa is still listening for the callback.",
                        );
                        send_callback_response(&mut stream, "400 Bad Request", &body);
                    }
                    CallbackParse::Code(code) => {
                        let body = callback_page(
                            "Spotify login complete",
                            "You can close this tab and return to ansa.",
                        );
                        send_callback_response(&mut stream, "200 OK", &body);
                        return Ok(code);
                    }
                    CallbackParse::Failed(message) => {
                        let body = callback_page("Spotify login failed", &message);
                        send_callback_response(&mut stream, "400 Bad Request", &body);
                        return Err(message);
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(error) => {
                return Err(format!("Spotify login callback listener failed: {error}"));
            }
        }
    }
}

/// Validates config, binds the loopback listener and builds the PKCE
/// authorize URL. Call on the UI thread, open the returned URL, then hand the
/// value to complete_spotify_login on a worker.
pub(crate) fn prepare_spotify_login() -> Result<PreparedSpotifyLogin, String> {
    let client_id = spotify_login_client_id().ok_or_else(|| {
        "Spotify login needs a public client id. Create a Spotify developer app, add http://127.0.0.1:8888/callback as a redirect URI, and set ANSA_SPOTIFY_CLIENT_ID.".to_owned()
    })?;
    let redirect = parse_loopback_redirect(&spotify_login_redirect_uri())?;
    let listener = TcpListener::bind((redirect.host.as_str(), redirect.port)).map_err(|error| {
        format!(
            "Could not listen on {}:{} for the Spotify login callback: {error}. Set ANSA_SPOTIFY_REDIRECT_URI to another registered loopback redirect URI.",
            redirect.host, redirect.port
        )
    })?;
    listener.set_nonblocking(true).map_err(|error| {
        format!("Could not configure the Spotify login callback listener: {error}")
    })?;
    let verifier = random_url_token(64)?;
    let challenge = pkce_challenge(&verifier);
    let state = random_url_token(32)?;
    let authorize_url = spotify_authorize_url(&client_id, &redirect.uri, &state, &challenge);
    Ok(PreparedSpotifyLogin {
        client_id,
        redirect,
        listener,
        verifier,
        state,
        authorize_url,
    })
}

fn exchange_spotify_code(
    client: &Client,
    client_id: &str,
    redirect_uri: &str,
    code: &str,
    verifier: &str,
) -> Result<SpotifyAuthTokens, String> {
    let response = client
        .post(SPOTIFY_TOKEN_URL)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("client_id", client_id),
            ("code_verifier", verifier),
        ])
        .send()
        .map_err(|error| friendly_error("Could not reach Spotify accounts", &error))?;
    let status = response.status();
    let body = read_bounded(response, MAX_TOKEN_BODY_BYTES)
        .map_err(|message| format!("Spotify token request: {message}"))?;
    if !status.is_success() {
        return Err(parse_spotify_auth_tokens(&body).err().unwrap_or_else(|| {
            format!("Spotify token endpoint returned HTTP {}", status.as_u16())
        }));
    }
    parse_spotify_auth_tokens(&body)
}

fn fetch_spotify_profile(client: &Client, access_token: &str) -> Option<String> {
    let response = client
        .get(SPOTIFY_PROFILE_URL)
        .header("Accept", "application/json")
        .bearer_auth(access_token)
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = read_bounded(response, MAX_TOKEN_BODY_BYTES).ok()?;
    match parse_spotify_profile(&body) {
        Ok(Some(name)) => Some(name),
        Ok(None) => Some("Spotify account".to_owned()),
        Err(_) => None,
    }
}

fn complete_spotify_login_inner(
    data_dir: &Path,
    prepared: PreparedSpotifyLogin,
) -> Result<String, String> {
    let code = extract_callback_code(&prepared.listener, &prepared.redirect, &prepared.state)?;
    let client = client()?;
    let tokens = exchange_spotify_code(
        &client,
        &prepared.client_id,
        &prepared.redirect.uri,
        &code,
        &prepared.verifier,
    )?;
    let refresh_token = tokens.refresh_token.ok_or_else(|| {
        "Spotify did not return a refresh token. Check that the developer app allows Authorization Code with PKCE and try again.".to_owned()
    })?;
    let display_name = fetch_spotify_profile(&client, &tokens.access_token)
        .unwrap_or_else(|| "Spotify account".to_owned());
    let login = StoredSpotifyLogin {
        access_token: tokens.access_token,
        refresh_token,
        expires_at: unix_now().saturating_add(tokens.expires_in),
        display_name: display_name.clone(),
        scope: tokens.scope,
    };
    save_spotify_login(data_dir, &login)?;
    Ok(display_name)
}

/// Waits for the loopback callback, exchanges the code and stores the sealed
/// token record. Runs on a worker thread.
pub(crate) fn complete_spotify_login(
    data_dir: &Path,
    prepared: PreparedSpotifyLogin,
) -> SpotifyLoginOutcome {
    match complete_spotify_login_inner(data_dir, prepared) {
        Ok(display_name) => SpotifyLoginOutcome::Success { display_name },
        Err(message) => SpotifyLoginOutcome::Failed { message },
    }
}

fn spotify_user_access_token(
    client: &Client,
    data_dir: &Path,
    force_refresh: bool,
) -> Result<Option<String>, String> {
    let Some(login) = load_spotify_login(data_dir)? else {
        return Ok(None);
    };
    if !force_refresh && login.expires_at > unix_now().saturating_add(60) {
        return Ok(Some(login.access_token));
    }
    let client_id = spotify_login_client_id().ok_or_else(|| {
        "Spotify login refresh needs ANSA_SPOTIFY_CLIENT_ID. Set the same public client id used to log in, then try again.".to_owned()
    })?;
    let response = client
        .post(SPOTIFY_TOKEN_URL)
        .header("Accept", "application/json")
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", login.refresh_token.as_str()),
            ("client_id", client_id.as_str()),
        ])
        .send()
        .map_err(|error| friendly_error("Could not reach Spotify accounts", &error))?;
    let status = response.status();
    let body = read_bounded(response, MAX_TOKEN_BODY_BYTES)
        .map_err(|message| format!("Spotify token refresh: {message}"))?;
    if !status.is_success() {
        let detail = parse_spotify_auth_tokens(&body)
            .err()
            .unwrap_or_else(|| format!("Spotify token refresh returned HTTP {}", status.as_u16()));
        if status.as_u16() == 400
            && (body.contains("invalid_grant") || detail.contains("invalid_grant"))
        {
            let _ = delete_spotify_login(data_dir);
            return Err(
                "Spotify login expired. Log in with Spotify again from the hub.".to_owned(),
            );
        }
        return Err(detail);
    }
    let tokens = parse_spotify_auth_tokens(&body)?;
    let refreshed = StoredSpotifyLogin {
        access_token: tokens.access_token,
        refresh_token: tokens.refresh_token.unwrap_or(login.refresh_token),
        expires_at: unix_now().saturating_add(tokens.expires_in),
        display_name: login.display_name,
        scope: tokens.scope.or(login.scope),
    };
    save_spotify_login(data_dir, &refreshed)?;
    Ok(Some(refreshed.access_token))
}

/// Resolves a GitHub token from `ANSA_GITHUB_TOKEN` or GitHub CLI, caching a
/// successful CLI token for a few minutes. The token stays in process memory.
fn github_token() -> Option<String> {
    static CACHE: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
    if let Ok(value) = std::env::var("ANSA_GITHUB_TOKEN") {
        let token = value.trim().to_owned();
        if valid_token(&token) {
            return Some(token);
        }
    }
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock()
        && let Some((token, at)) = guard.as_ref()
        && at.elapsed() < GITHUB_TOKEN_CACHE_TTL
    {
        return Some(token.clone());
    }
    let output = Command::new("gh").args(["auth", "token"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let token = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    if !valid_token(&token) {
        return None;
    }
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((token.clone(), Instant::now()));
    }
    Some(token)
}

fn valid_token(token: &str) -> bool {
    !token.is_empty() && token.len() <= 1024 && token.bytes().all(|byte| byte.is_ascii_graphic())
}

fn fetch_github(load: &GithubLoad) -> RemoteOutcome {
    let url = match github_api_url(load) {
        Ok(url) => url,
        Err(message) => return failed(message),
    };
    let token = github_token();
    if load.needs_token() && token.is_none() {
        return failed(
            "GitHub token required. Set ANSA_GITHUB_TOKEN, or install GitHub CLI and run `gh auth login`, then try again.",
        );
    }
    let client = match client() {
        Ok(client) => client,
        Err(message) => return failed(message),
    };
    let mut request = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(token) = &token {
        request = request.bearer_auth(token);
    }
    let response = match request.send() {
        Ok(response) => response,
        Err(error) => return failed(friendly_error("Could not reach GitHub", &error)),
    };
    let status = response.status();
    let body = match read_bounded(response, MAX_GITHUB_BODY_BYTES) {
        Ok(body) => body,
        Err(message) => return failed(format!("GitHub: {message}")),
    };
    if !status.is_success() {
        let base = match parse_github_response(load, &body) {
            Err(message) => message,
            Ok(_) => format!("GitHub API returned HTTP {}", status.as_u16()),
        };
        let guidance = if load.needs_token() && matches!(status.as_u16(), 401 | 403 | 404) {
            " Check ANSA_GITHUB_TOKEN or `gh auth status`."
        } else if status.as_u16() == 403 {
            " GitHub may be rate-limiting unauthenticated searches; try again later or set ANSA_GITHUB_TOKEN."
        } else {
            ""
        };
        return failed(format!("{base}{guidance}"));
    }
    match parse_github_response(load, &body) {
        Ok(results) => {
            let notice = if results.is_empty() {
                Some(github_empty_notice(load))
            } else {
                None
            };
            RemoteOutcome::Loaded {
                load: RemoteLoad::Github(load.clone()),
                results,
                notice,
            }
        }
        Err(message) => failed(message),
    }
}

struct SpotifyCredentials {
    client_id: String,
    client_secret: String,
}

fn spotify_credentials() -> Option<SpotifyCredentials> {
    let client_id = std::env::var("ANSA_SPOTIFY_CLIENT_ID")
        .ok()?
        .trim()
        .to_owned();
    let client_secret = std::env::var("ANSA_SPOTIFY_CLIENT_SECRET")
        .ok()?
        .trim()
        .to_owned();
    if client_id.is_empty() || client_secret.is_empty() {
        return None;
    }
    Some(SpotifyCredentials {
        client_id,
        client_secret,
    })
}

fn spotify_token_cache() -> &'static Mutex<Option<(String, Instant)>> {
    static CACHE: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn spotify_client_token(client: &Client, force_refresh: bool) -> Result<String, String> {
    let cache = spotify_token_cache();
    if !force_refresh
        && let Ok(guard) = cache.lock()
        && let Some((token, at)) = guard.as_ref()
        && at.elapsed() < TOKEN_CACHE_TTL
    {
        return Ok(token.clone());
    }
    let credentials = spotify_credentials().ok_or_else(|| {
        "Spotify search needs ANSA_SPOTIFY_CLIENT_ID and ANSA_SPOTIFY_CLIENT_SECRET unless you log in with Spotify.".to_owned()
    })?;
    let response = client
        .post(SPOTIFY_TOKEN_URL)
        .header("Accept", "application/json")
        .basic_auth(&credentials.client_id, Some(&credentials.client_secret))
        .form(&[("grant_type", "client_credentials")])
        .send()
        .map_err(|error| friendly_error("Could not reach Spotify accounts", &error))?;
    let status = response.status();
    let body = read_bounded(response, MAX_TOKEN_BODY_BYTES)
        .map_err(|message| format!("Spotify token request: {message}"))?;
    if !status.is_success() {
        let detail = parse_spotify_token(&body)
            .err()
            .unwrap_or_else(|| format!("Spotify token endpoint returned HTTP {}", status.as_u16()));
        return Err(detail);
    }
    let token = parse_spotify_token(&body)?;
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((token.clone(), Instant::now()));
    }
    Ok(token)
}

fn clear_spotify_token() {
    if let Ok(mut guard) = spotify_token_cache().lock() {
        *guard = None;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpotifyTokenSource {
    User,
    Client,
}

fn spotify_access_token(
    client: &Client,
    data_dir: &Path,
    force_refresh: bool,
) -> Result<(String, SpotifyTokenSource), String> {
    if let Some(token) = spotify_user_access_token(client, data_dir, force_refresh)? {
        return Ok((token, SpotifyTokenSource::User));
    }
    if spotify_credentials().is_some() {
        let token = spotify_client_token(client, force_refresh)?;
        return Ok((token, SpotifyTokenSource::Client));
    }
    Err(
        "Log in with Spotify from the hub, or set ANSA_SPOTIFY_CLIENT_ID and ANSA_SPOTIFY_CLIENT_SECRET for app-only catalog search."
            .to_owned(),
    )
}

fn fetch_spotify(search: &SpotifySearch, data_dir: &Path) -> RemoteOutcome {
    if search.query().trim().is_empty() {
        return failed("Type a search term for Spotify first.");
    }
    let client = match client() {
        Ok(client) => client,
        Err(message) => return failed(message),
    };
    let url = spotify_search_url(search);
    let mut last_error = String::new();
    for attempt in 0..2 {
        let (token, source) = match spotify_access_token(&client, data_dir, attempt > 0) {
            Ok(token) => token,
            Err(message) => return failed(message),
        };
        let response = match client
            .get(&url)
            .header("Accept", "application/json")
            .bearer_auth(&token)
            .send()
        {
            Ok(response) => response,
            Err(error) => return failed(friendly_error("Could not reach Spotify", &error)),
        };
        let status = response.status();
        let body = match read_bounded(response, MAX_SPOTIFY_BODY_BYTES) {
            Ok(body) => body,
            Err(message) => return failed(format!("Spotify: {message}")),
        };
        if status.as_u16() == 401 && attempt == 0 {
            if source == SpotifyTokenSource::Client {
                clear_spotify_token();
            }
            last_error = "Spotify rejected the access token.".to_owned();
            continue;
        }
        if !status.is_success() {
            let message = parse_spotify_search(search, &body)
                .err()
                .unwrap_or_else(|| format!("Spotify API returned HTTP {}", status.as_u16()));
            return failed(message);
        }
        return match parse_spotify_search(search, &body) {
            Ok((results, notice)) => RemoteOutcome::Loaded {
                load: RemoteLoad::Spotify(search.clone()),
                results,
                notice,
            },
            Err(message) => failed(message),
        };
    }
    failed(if last_error.is_empty() {
        "Spotify search failed.".to_owned()
    } else {
        last_error
    })
}

/// Performs one remote load synchronously on the calling worker thread.
pub(crate) fn fetch_remote(load: &RemoteLoad, data_dir: &Path) -> RemoteOutcome {
    match load {
        RemoteLoad::Github(load) => fetch_github(load),
        RemoteLoad::Spotify(search) => fetch_spotify(search, data_dir),
    }
}

/// Result of loading the official extension catalog index.
#[derive(Debug)]
pub(crate) enum CatalogLoadOutcome {
    Loaded {
        entries: Vec<CatalogEntry>,
        base_url: String,
    },
    Failed {
        message: String,
    },
}

/// Downloads and validates `useansa/extensions/index.json`.
pub(crate) fn fetch_extension_catalog() -> CatalogLoadOutcome {
    let url = extension_catalog_url();
    let base_url = match catalog_base_url(&url) {
        Ok(base) => base,
        Err(message) => return CatalogLoadOutcome::Failed { message },
    };
    let client = match client() {
        Ok(client) => client,
        Err(message) => return CatalogLoadOutcome::Failed { message },
    };
    let response = match client.get(&url).header("Accept", "application/json").send() {
        Ok(response) => response,
        Err(error) => {
            return CatalogLoadOutcome::Failed {
                message: friendly_error("Could not reach the extension catalog", &error),
            };
        }
    };
    let status = response.status();
    let body = match read_bounded(response, MAX_CATALOG_BYTES) {
        Ok(body) => body,
        Err(message) => {
            return CatalogLoadOutcome::Failed {
                message: format!("Extension catalog: {message}"),
            };
        }
    };
    if !status.is_success() {
        return CatalogLoadOutcome::Failed {
            message: format!(
                "Extension catalog returned HTTP {}. Check your connection or try again later.",
                status.as_u16()
            ),
        };
    }
    match parse_extension_catalog(&body) {
        Ok(catalog) => CatalogLoadOutcome::Loaded {
            entries: catalog.extensions,
            base_url,
        },
        Err(message) => CatalogLoadOutcome::Failed { message },
    }
}

/// Downloads one package folder manifest, validates it against the catalog
/// entry and returns the parsed package plus the exact JSON to install.
pub(crate) fn download_catalog_package(
    base_url: &str,
    entry: &CatalogEntry,
) -> Result<(CatalogPackage, String), String> {
    let url = catalog_package_url(base_url, entry)?;
    let client = client()?;
    let response = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .map_err(|error| friendly_error("Could not reach the extension package", &error))?;
    let status = response.status();
    let body = read_bounded(response, MAX_CATALOG_PACKAGE_BYTES)
        .map_err(|message| format!("Extension package: {message}"))?;
    if !status.is_success() {
        return Err(format!(
            "Extension package for “{}” returned HTTP {}.",
            entry.name,
            status.as_u16()
        ));
    }
    let package = parse_catalog_package(&body)?;
    package.matches_entry(entry)?;
    Ok((package, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_vector() {
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn loopback_redirect_validation() {
        let redirect = parse_loopback_redirect("http://127.0.0.1:8888/callback").unwrap();
        assert_eq!(redirect.host, "127.0.0.1");
        assert_eq!(redirect.port, 8888);
        assert_eq!(redirect.path, "/callback");
        assert!(parse_loopback_redirect("http://localhost:9000/cb").is_err());
        assert!(parse_loopback_redirect("https://127.0.0.1:8888/callback").is_err());
        assert!(parse_loopback_redirect("http://example.com:8888/callback").is_err());
        assert!(parse_loopback_redirect("http://127.0.0.1/callback").is_err());
        assert!(parse_loopback_redirect("http://127.0.0.1:8888/callback?x=1").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn sealed_spotify_login_roundtrips_and_logs_out() {
        let dir = tempfile::tempdir().unwrap();
        let login = StoredSpotifyLogin {
            access_token: "access-token-value".to_owned(),
            refresh_token: "refresh-token-value".to_owned(),
            expires_at: unix_now() + 3600,
            display_name: "Ada".to_owned(),
            scope: Some("user-read-private".to_owned()),
        };
        save_spotify_login(dir.path(), &login).unwrap();
        assert_eq!(spotify_session_label(dir.path()).as_deref(), Some("Ada"));
        let loaded = load_spotify_login(dir.path()).unwrap().unwrap();
        assert_eq!(loaded.refresh_token, "refresh-token-value");
        assert_eq!(loaded.display_name, "Ada");
        for entry in std::fs::read_dir(dir.path().join("vault").join("secrets")).unwrap() {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains("refresh-token-value"));
            assert!(!text.contains("access-token-value"));
        }
        spotify_logout(dir.path()).unwrap();
        assert!(load_spotify_login(dir.path()).unwrap().is_none());
    }

    #[test]
    fn callback_listener_returns_code_and_completion_page() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let redirect = LoopbackRedirect {
            host: "127.0.0.1".to_owned(),
            port,
            path: "/callback".to_owned(),
            uri: format!("http://127.0.0.1:{port}/callback"),
        };
        let request = format!(
            "GET /callback?code=code_123&state=state_9 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        let client = thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            stream.write_all(request.as_bytes()).unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            response
        });
        let code = extract_callback_code(&listener, &redirect, "state_9").unwrap();
        assert_eq!(code, "code_123");
        let response = client.join().unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("Spotify login complete"));
    }

    #[test]
    fn callback_request_validates_path_state_and_errors() {
        let redirect = parse_loopback_redirect("http://127.0.0.1:8888/callback").unwrap();
        let request =
            |target: &str| format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:8888\r\n\r\n");
        assert_eq!(
            evaluate_callback_request(
                &request("/callback?code=abc123&state=state_1"),
                &redirect,
                "state_1"
            ),
            CallbackParse::Code("abc123".to_owned())
        );
        assert_eq!(
            evaluate_callback_request(&request("/favicon.ico"), &redirect, "state_1"),
            CallbackParse::Pending
        );
        assert_eq!(
            evaluate_callback_request(
                &request("/callback?code=abc123&state=wrong"),
                &redirect,
                "state_1"
            ),
            CallbackParse::Failed(
                "Spotify login callback did not match this login request. Try again.".to_owned()
            )
        );
        let error = evaluate_callback_request(
            &request(
                "/callback?error=access_denied&error_description=User%20cancelled&state=state_1",
            ),
            &redirect,
            "state_1",
        );
        assert!(matches!(
            error,
            CallbackParse::Failed(message) if message.contains("User cancelled")
        ));
        assert_eq!(percent_decode("a%20b+c%2Fd"), "a b c/d");
    }
}
