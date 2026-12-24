//! Spotify: playback controls, app/web links, link normalization and Spotify
//! Web API search response parsing.

use serde_json::Value;

use crate::templates::{is_spotify_uri, is_valid_https_url, percent_encode, truncate_chars};
use crate::{
    ExtensionAction, ExtensionOutput, ExtensionResult, ExtensionSecondaryAction, MediaCommand,
    SpotifyCategory, SpotifySearch,
};

const LINK_KINDS: &[&str] = &[
    "track",
    "album",
    "playlist",
    "artist",
    "episode",
    "show",
    "audiobook",
];

/// Default loopback redirect URI for desktop OAuth. It must be registered
/// verbatim in the Spotify developer dashboard, or overridden with
/// `ANSA_SPOTIFY_REDIRECT_URI`.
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

fn valid_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// True when both Spotify client credentials are present in the environment.
/// They are used only for catalog search via the Client Credentials flow when
/// no Spotify user login is stored.
pub fn credentials_available() -> bool {
    login_client_id().is_some() && non_empty_env("ANSA_SPOTIFY_CLIENT_SECRET")
}

fn non_empty_env(key: &str) -> bool {
    std::env::var(key)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

/// Public OAuth client id from `ANSA_SPOTIFY_CLIENT_ID`. Desktop login uses
/// Authorization Code + PKCE and does not need the client secret.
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

fn open_app(
    id: &str,
    title: impl Into<String>,
    subtitle: &str,
    uri: String,
    detail: String,
) -> ExtensionResult {
    debug_assert!(is_spotify_uri(&uri), "invalid Spotify URI: {uri}");
    ExtensionResult {
        id: id.to_owned(),
        title: title.into(),
        subtitle: subtitle.to_owned(),
        badge: "app".to_owned(),
        detail,
        target: uri.clone(),
        swatch: None,
        section: None,
        action: ExtensionAction::OpenUri { uri },
        secondary_actions: Vec::new(),
    }
}

fn open_web(
    id: &str,
    title: impl Into<String>,
    subtitle: &str,
    url: String,
    detail: String,
) -> ExtensionResult {
    debug_assert!(is_valid_https_url(&url), "invalid Spotify URL: {url}");
    ExtensionResult {
        id: id.to_owned(),
        title: title.into(),
        subtitle: subtitle.to_owned(),
        badge: "web".to_owned(),
        detail,
        target: url.clone(),
        swatch: None,
        section: None,
        action: ExtensionAction::OpenUrl { url },
        secondary_actions: Vec::new(),
    }
}

fn media_row(command: MediaCommand, section: &str) -> ExtensionResult {
    ExtensionResult {
        id: format!("media-{}", command.wire()),
        title: command.label().to_owned(),
        subtitle: "System media control".to_owned(),
        badge: "media".to_owned(),
        detail: format!(
            "{}\nUses the operating system's media integration: Windows media keys, Spotify AppleScript on macOS, or playerctl on Linux. Whatever app is currently playing receives the command.",
            command.label()
        ),
        target: command.wire().to_owned(),
        swatch: None,
        section: Some(section.to_owned()),
        action: ExtensionAction::Media { command },
        secondary_actions: Vec::new(),
    }
}

/// Parses `spotify:kind:id` and `https://open.spotify.com/kind/id` inputs.
fn parse_link(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("spotify:") {
        let mut parts = trimmed.split(':');
        let _scheme = parts.next()?;
        let kind = parts.next()?.to_ascii_lowercase();
        let id = parts.next()?;
        if parts.next().is_some() || !LINK_KINDS.contains(&kind.as_str()) || !valid_id(id) {
            return None;
        }
        return Some((
            format!("spotify:{kind}:{id}"),
            format!("https://open.spotify.com/{kind}/{id}"),
        ));
    }
    for prefix in [
        "https://open.spotify.com/",
        "http://open.spotify.com/",
        "https://play.spotify.com/",
        "open.spotify.com/",
    ] {
        if lower.starts_with(prefix) {
            let mut path = trimmed[prefix.len()..]
                .split(['?', '#'])
                .next()
                .unwrap_or_default();
            path = path.trim_matches('/');
            let mut segments = path.split('/');
            let first = segments.next().unwrap_or_default();
            let kind = if first.to_ascii_lowercase().starts_with("intl-") {
                segments.next().unwrap_or_default()
            } else {
                first
            };
            let kind = kind.to_ascii_lowercase();
            let id = segments.next().unwrap_or_default();
            if segments.next().is_some() || !LINK_KINDS.contains(&kind.as_str()) || !valid_id(id) {
                return None;
            }
            return Some((
                format!("spotify:{kind}:{id}"),
                format!("https://open.spotify.com/{kind}/{id}"),
            ));
        }
    }
    None
}

fn link_like(input: &str) -> bool {
    let lower = input.trim().to_ascii_lowercase();
    lower.starts_with("spotify:")
        || lower.starts_with("https://open.spotify.com/")
        || lower.starts_with("http://open.spotify.com/")
        || lower.starts_with("https://play.spotify.com/")
        || lower.starts_with("open.spotify.com/")
}

/// Splits an optional category prefix (`tracks`, `albums`, `artists`,
/// `playlists`) from the search term. A prefix without a term is treated as a
/// plain query.
fn split_category(input: &str) -> (SpotifyCategory, &str) {
    let (head, rest) = match input.split_once(char::is_whitespace) {
        Some((head, rest)) => (head, rest.trim()),
        None => (input, ""),
    };
    if rest.is_empty() {
        return (SpotifyCategory::All, input);
    }
    let category = match head.to_ascii_lowercase().as_str() {
        "track" | "tracks" | "song" | "songs" => SpotifyCategory::Tracks,
        "album" | "albums" => SpotifyCategory::Albums,
        "artist" | "artists" => SpotifyCategory::Artists,
        "playlist" | "playlists" => SpotifyCategory::Playlists,
        _ => SpotifyCategory::All,
    };
    if category == SpotifyCategory::All {
        (SpotifyCategory::All, input)
    } else {
        (category, rest)
    }
}

/// Remote search plan for a non-link query. Credentials are checked by the
/// caller through [`credentials_available`].
pub fn remote_plan(input: &str) -> Option<SpotifySearch> {
    let input = input.trim();
    if input.is_empty() || link_like(input) {
        return None;
    }
    let (category, query) = split_category(input);
    Some(match category {
        SpotifyCategory::All => SpotifySearch::All(query.to_owned()),
        SpotifyCategory::Tracks => SpotifySearch::Tracks(query.to_owned()),
        SpotifyCategory::Albums => SpotifySearch::Albums(query.to_owned()),
        SpotifyCategory::Artists => SpotifySearch::Artists(query.to_owned()),
        SpotifyCategory::Playlists => SpotifySearch::Playlists(query.to_owned()),
    })
}

/// Builds the Spotify Web API search URL for a remote search.
pub fn spotify_search_url(search: &SpotifySearch) -> String {
    let types = match search.category() {
        SpotifyCategory::All => "track,album,artist,playlist",
        SpotifyCategory::Tracks => "track",
        SpotifyCategory::Albums => "album",
        SpotifyCategory::Artists => "artist",
        SpotifyCategory::Playlists => "playlist",
    };
    format!(
        "https://api.spotify.com/v1/search?q={}&type={types}&limit=6",
        percent_encode(search.query().trim())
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
/// Missing display names are valid and return `None`.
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

fn search_fallback(input: &str, account: Option<&str>, catalog_available: bool) -> ExtensionOutput {
    let (_, query) = split_category(input);
    let shown = truncate_chars(query, 52);
    let encoded = percent_encode(query);
    let app_uri = format!("spotify:search:{encoded}");
    let web_url = format!("https://open.spotify.com/search/{encoded}");
    let mut app = open_app(
        "search-app",
        format!("Search Spotify for “{shown}”"),
        "Open the Spotify app and search",
        app_uri.clone(),
        format!("Opens the Spotify app with the search {app_uri}."),
    );
    app.section = Some("Open in Spotify".to_owned());
    let mut web = open_web(
        "search-web",
        format!("Search the Spotify web player for “{shown}”"),
        "open.spotify.com/search",
        web_url.clone(),
        format!("Opens {web_url} in your browser."),
    );
    web.section = Some("Open in browser".to_owned());
    let notice = if account.is_some() || catalog_available {
        None
    } else if login_configured() {
        Some("Log in with Spotify to search the catalog here, or set ANSA_SPOTIFY_CLIENT_SECRET for app-only search.".to_owned())
    } else {
        Some(
            "Tip: set ANSA_SPOTIFY_CLIENT_ID to log in with Spotify and search tracks, albums, artists and playlists directly in ansa."
                .to_owned(),
        )
    };
    ExtensionOutput {
        results: vec![app, web],
        notice,
    }
}

fn account_row(account: Option<&str>, login_ready: bool) -> ExtensionResult {
    if let Some(name) = account {
        return ExtensionResult {
            id: "spotify-account".to_owned(),
            title: format!("Signed in as {name}"),
            subtitle: "Spotify account · manage in browser".to_owned(),
            badge: "account".to_owned(),
            detail: format!(
                "Spotify login is active for {name}. Search uses your account, and the login is sealed in the OS credential vault. Manage your plan and profile at https://www.spotify.com/account/overview/."
            ),
            target: "https://www.spotify.com/account/overview/".to_owned(),
            swatch: None,
            section: Some("Account".to_owned()),
            action: ExtensionAction::OpenUrl {
                url: "https://www.spotify.com/account/overview/".to_owned(),
            },
            secondary_actions: Vec::new(),
        };
    }
    let subtitle = if login_ready {
        "Connect your account in the browser"
    } else {
        "Set ANSA_SPOTIFY_CLIENT_ID and add the redirect URI first"
    };
    ExtensionResult {
        id: "spotify-login".to_owned(),
        title: "Log in with Spotify".to_owned(),
        subtitle: subtitle.to_owned(),
        badge: "login".to_owned(),
        detail: format!(
            "Starts Spotify Authorization Code + PKCE login in your browser using a loopback callback at {}. The refresh token is stored only in the OS credential vault, and you can log out at any time.",
            login_redirect_uri()
        ),
        target: "Spotify OAuth login (PKCE)".to_owned(),
        swatch: None,
        section: Some("Account".to_owned()),
        action: ExtensionAction::SpotifyLogin,
        secondary_actions: Vec::new(),
    }
}

fn logout_row(account: &str) -> ExtensionResult {
    ExtensionResult {
        id: "spotify-logout".to_owned(),
        title: "Log out of Spotify".to_owned(),
        subtitle: format!("Remove the stored login for {account}"),
        badge: "logout".to_owned(),
        detail: "Deletes the Spotify login tokens from the OS credential vault on this device. Searches fall back to app/web links or client credentials afterward.".to_owned(),
        target: "Spotify logout".to_owned(),
        swatch: None,
        section: Some("Account".to_owned()),
        action: ExtensionAction::SpotifyLogout,
        secondary_actions: Vec::new(),
    }
}

fn hub_output(account: Option<&str>, credentials: bool, login_ready: bool) -> ExtensionOutput {
    let mut rows = vec![account_row(account, login_ready)];
    if let Some(name) = account {
        rows.push(logout_row(name));
    }
    rows.extend([
        media_row(MediaCommand::PlayPause, "Playback"),
        media_row(MediaCommand::Next, "Playback"),
        media_row(MediaCommand::Previous, "Playback"),
    ]);
    let mut open_row =
        |id: &str, title: &str, subtitle: &str, uri: bool, url: &str, detail: String| {
            let mut row = if uri {
                open_app(id, title, subtitle, url.to_owned(), detail)
            } else {
                open_web(id, title, subtitle, url.to_owned(), detail)
            };
            row.section = Some("Open".to_owned());
            rows.push(row);
        };
    open_row(
        "open-app",
        "Open Spotify",
        "Open the Spotify desktop app",
        true,
        "spotify:",
        "Opens the Spotify app. If Spotify is not installed, use the web player row.".to_owned(),
    );
    open_row(
        "open-web",
        "Open Spotify web player",
        "open.spotify.com",
        false,
        "https://open.spotify.com/",
        "Opens the Spotify web player in your browser.".to_owned(),
    );
    open_row(
        "liked-songs",
        "Liked Songs",
        "Open your Liked Songs in the web player",
        false,
        "https://open.spotify.com/collection/tracks",
        "Opens your Liked Songs collection in the Spotify web player.".to_owned(),
    );
    open_row(
        "your-library",
        "Your Library",
        "Open your library in the web player",
        false,
        "https://open.spotify.com/collection/playlists",
        "Opens your library playlists in the Spotify web player.".to_owned(),
    );
    let notice = if let Some(name) = account {
        format!(
            "Signed in as {name}. Type to search tracks, albums, artists and playlists with your Spotify account."
        )
    } else if credentials {
        "Type to search tracks, albums, artists and playlists. Prefix with tracks, albums, artists or playlists to narrow results. Playback rows use OS media controls."
            .to_owned()
    } else if login_ready {
        "Playback rows use OS media controls. Choose Log in with Spotify to search with your account, or add ANSA_SPOTIFY_CLIENT_SECRET for app-only search."
            .to_owned()
    } else {
        "Playback rows use OS media controls. Type to open in Spotify; set ANSA_SPOTIFY_CLIENT_ID to log in and search the catalog here."
            .to_owned()
    };
    ExtensionOutput {
        results: rows,
        notice: Some(notice),
    }
}

fn query_with_state(
    input: &str,
    account: Option<&str>,
    credentials: bool,
    login_ready: bool,
) -> ExtensionOutput {
    let input = input.trim();
    if input.is_empty() {
        return hub_output(account, credentials, login_ready);
    }
    if link_like(input) {
        let Some((uri, web)) = parse_link(input) else {
            return ExtensionOutput {
                results: Vec::new(),
                notice: Some(
                    "That Spotify link is not recognized. Use a track, album, playlist, artist, episode, show or audiobook link."
                        .to_owned(),
                ),
            };
        };
        return ExtensionOutput {
            results: vec![
                open_app(
                    "link-app",
                    "Open in Spotify",
                    "Open this link in the Spotify app",
                    uri.clone(),
                    format!("Opens the Spotify app and navigates to {uri}."),
                ),
                open_web(
                    "link-web",
                    "Open in the Spotify web player",
                    "open.spotify.com",
                    web.clone(),
                    format!("Opens {web} in your browser."),
                ),
                ExtensionResult {
                    id: "copy-uri".to_owned(),
                    title: "Copy Spotify URI".to_owned(),
                    subtitle: "Copy the spotify: link".to_owned(),
                    badge: "copy".to_owned(),
                    detail: format!("Copies {uri} to your clipboard."),
                    target: uri.clone(),
                    swatch: None,
                    section: None,
                    action: ExtensionAction::Copy { text: uri },
                    secondary_actions: Vec::new(),
                },
            ],
            notice: None,
        };
    }
    search_fallback(input, account, account.is_some() || credentials)
}

/// Runs the Spotify extension for `input`. Remote catalog search is scheduled
/// by the shell when a Spotify login or client credentials are available.
pub fn query(input: &str, account: Option<&str>) -> ExtensionOutput {
    query_with_state(input, account, credentials_available(), login_configured())
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn joined_names(value: &Value, array_key: &str, name_key: &str) -> String {
    let names: Vec<&str> = value
        .get(array_key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get(name_key).and_then(Value::as_str))
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    if names.is_empty() {
        "Unknown artist".to_owned()
    } else {
        names.join(", ")
    }
}

fn external_url(value: &Value) -> String {
    value
        .get("external_urls")
        .and_then(|urls| urls.get("spotify"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn uri_for(value: &Value, kind: &str) -> Option<String> {
    if let Some(uri) = value.get("uri").and_then(Value::as_str)
        && is_spotify_uri(uri)
    {
        return Some(uri.to_owned());
    }
    let id = text(value, "id");
    if valid_id(id) {
        let uri = format!("spotify:{kind}:{id}");
        is_spotify_uri(&uri).then_some(uri)
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn spotify_result(
    id: String,
    title: String,
    subtitle: String,
    badge: &str,
    section: &str,
    detail: String,
    uri: String,
    web: String,
) -> Option<ExtensionResult> {
    if !is_spotify_uri(&uri) || !is_valid_https_url(&web) {
        return None;
    }
    Some(ExtensionResult {
        id,
        title,
        subtitle,
        badge: badge.to_owned(),
        detail,
        target: uri.clone(),
        swatch: None,
        section: Some(section.to_owned()),
        action: ExtensionAction::OpenUri { uri },
        secondary_actions: vec![
            ExtensionSecondaryAction::new(
                "Open in Web Player",
                ExtensionAction::OpenUrl { url: web.clone() },
            ),
            ExtensionSecondaryAction::new("Copy Spotify URL", ExtensionAction::Copy { text: web }),
        ],
    })
}

fn duration(ms: u64) -> String {
    let total = ms / 1000;
    format!("{}:{:02}", total / 60, total % 60)
}

fn parse_tracks(value: &Value) -> Vec<ExtensionResult> {
    let Some(items) = value
        .get("tracks")
        .and_then(|tracks| tracks.get("items"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let name = text(item, "name");
            let id = text(item, "id");
            if name.is_empty() || id.is_empty() {
                return None;
            }
            let artists = joined_names(item, "artists", "name");
            let album = item.get("album");
            let album_name = album.map(|album| text(album, "name")).unwrap_or_default();
            let release = album.map(|album| text(album, "release_date")).unwrap_or_default();
            let ms = item.get("duration_ms").and_then(Value::as_u64).unwrap_or(0);
            let popularity = item.get("popularity").and_then(Value::as_u64).unwrap_or(0);
            let uri = uri_for(item, "track")?;
            let web = external_url(item);
            let subtitle = if album_name.is_empty() {
                artists.clone()
            } else {
                format!("{artists} · {album_name}")
            };
            let detail = format!(
                "Track · {artists}\nAlbum: {album_name}{}\nDuration {} · Popularity {popularity}\n{}",
                if release.is_empty() { String::new() } else { format!(" ({release})") },
                duration(ms),
                web
            );
            spotify_result(
                format!("track-{id}"),
                truncate_chars(name, 140),
                truncate_chars(&subtitle, 160),
                "track",
                "Tracks",
                detail,
                uri,
                web,
            )
        })
        .collect()
}

fn parse_albums(value: &Value) -> Vec<ExtensionResult> {
    let Some(items) = value
        .get("albums")
        .and_then(|albums| albums.get("items"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let name = text(item, "name");
            let id = text(item, "id");
            if name.is_empty() || id.is_empty() {
                return None;
            }
            let artists = joined_names(item, "artists", "name");
            let release = text(item, "release_date");
            let total = item
                .get("total_tracks")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let kind = text(item, "album_type");
            let uri = uri_for(item, "album")?;
            let web = external_url(item);
            let detail = format!(
                "Album · {artists}\nReleased {release} · {total} track(s){}\n{web}",
                if kind.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", kind)
                }
            );
            spotify_result(
                format!("album-{id}"),
                truncate_chars(name, 140),
                truncate_chars(&format!("{artists} · {release} · {total} tracks"), 160),
                "album",
                "Albums",
                detail,
                uri,
                web,
            )
        })
        .collect()
}

fn parse_artists(value: &Value) -> Vec<ExtensionResult> {
    let Some(items) = value
        .get("artists")
        .and_then(|artists| artists.get("items"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let name = text(item, "name");
            let id = text(item, "id");
            if name.is_empty() || id.is_empty() {
                return None;
            }
            let followers = item
                .get("followers")
                .and_then(|followers| followers.get("total"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let genres: Vec<&str> = item
                .get("genres")
                .and_then(Value::as_array)
                .map(|genres| genres.iter().filter_map(Value::as_str).take(3).collect())
                .unwrap_or_default();
            let uri = uri_for(item, "artist")?;
            let web = external_url(item);
            let genre_text = if genres.is_empty() {
                String::new()
            } else {
                format!(" · {}", genres.join(", "))
            };
            let detail = format!(
                "Artist · {followers} followers{}\n{web}",
                if genres.is_empty() {
                    String::new()
                } else {
                    format!("\nGenres: {}", genres.join(", "))
                }
            );
            spotify_result(
                format!("artist-{id}"),
                truncate_chars(name, 140),
                truncate_chars(&format!("Artist · {followers} followers{genre_text}"), 160),
                "artist",
                "Artists",
                detail,
                uri,
                web,
            )
        })
        .collect()
}

fn parse_playlists(value: &Value) -> Vec<ExtensionResult> {
    let Some(items) = value
        .get("playlists")
        .and_then(|playlists| playlists.get("items"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let name = text(item, "name");
            let id = text(item, "id");
            if name.is_empty() || id.is_empty() {
                return None;
            }
            let owner = item
                .get("owner")
                .map(|owner| text(owner, "display_name"))
                .filter(|owner| !owner.is_empty())
                .unwrap_or("Spotify");
            let total = item
                .get("tracks")
                .and_then(|tracks| tracks.get("total"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let description = text(item, "description");
            let uri = uri_for(item, "playlist")?;
            let web = external_url(item);
            let detail = format!(
                "Playlist · by {owner} · {total} track(s)\n{}\n{web}",
                if description.is_empty() {
                    "No description."
                } else {
                    description
                }
            );
            spotify_result(
                format!("playlist-{id}"),
                truncate_chars(name, 140),
                truncate_chars(&format!("Playlist · by {owner} · {total} tracks"), 160),
                "playlist",
                "Playlists",
                detail,
                uri,
                web,
            )
        })
        .collect()
}

/// Parses a Spotify Web API search response for `search`'s category.
pub fn parse_spotify_search(
    search: &SpotifySearch,
    body: &str,
) -> Result<(Vec<ExtensionResult>, Option<String>), String> {
    if body.len() > 4 * 1024 * 1024 {
        return Err("Spotify response was too large and was ignored.".to_owned());
    }
    let value: Value = serde_json::from_str(body)
        .map_err(|_| "Spotify returned an unreadable response.".to_owned())?;
    if let Some(message) = value
        .get("error")
        .and_then(|error| error.get("message"))
        .and_then(Value::as_str)
    {
        return Err(format!("Spotify API: {}", truncate_chars(message, 160)));
    }
    let rows = match search.category() {
        SpotifyCategory::All => {
            let mut rows = parse_tracks(&value);
            rows.extend(parse_albums(&value));
            rows.extend(parse_artists(&value));
            rows.extend(parse_playlists(&value));
            rows
        }
        SpotifyCategory::Tracks => parse_tracks(&value),
        SpotifyCategory::Albums => parse_albums(&value),
        SpotifyCategory::Artists => parse_artists(&value),
        SpotifyCategory::Playlists => parse_playlists(&value),
    };
    let notice = if rows.is_empty() {
        Some(format!(
            "No Spotify {} matched “{}”.",
            search.category().label(),
            truncate_chars(search.query().trim(), 48)
        ))
    } else {
        None
    };
    Ok((rows, notice))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_query(input: &str) -> ExtensionOutput {
        query_with_state(input, None, false, false)
    }

    #[test]
    fn empty_query_offers_playback_controls_and_open_rows() {
        let output = query_with_state("", None, false, false);
        assert_eq!(output.results.len(), 8);
        let commands: Vec<MediaCommand> = output
            .results
            .iter()
            .filter_map(|row| match &row.action {
                ExtensionAction::Media { command } => Some(*command),
                _ => None,
            })
            .collect();
        assert_eq!(
            commands,
            [
                MediaCommand::PlayPause,
                MediaCommand::Next,
                MediaCommand::Previous
            ]
        );
        assert_eq!(output.results[0].section.as_deref(), Some("Account"));
        let playback = output
            .results
            .iter()
            .find(|row| row.section.as_deref() == Some("Playback"))
            .unwrap();
        assert_eq!(playback.title, "Play / Pause");
        assert!(output.results.iter().any(|row| row.id == "open-app"));
        assert!(output.results.iter().any(|row| row.id == "liked-songs"));
        let login = output
            .results
            .iter()
            .find(|row| row.id == "spotify-login")
            .expect("login row");
        assert_eq!(login.action, ExtensionAction::SpotifyLogin);
        assert_eq!(login.section.as_deref(), Some("Account"));
        assert_eq!(output.results[0].id, "spotify-login");
        assert!(output.notice.unwrap().contains("OS media controls"));
    }

    #[test]
    fn logged_in_hub_shows_account_and_logout_rows() {
        let output = query_with_state("", Some("Ada"), true, true);
        assert!(output.results.iter().any(|row| row.id == "spotify-account"
            && row.title == "Signed in as Ada"
            && matches!(row.action, ExtensionAction::OpenUrl { .. })));
        let logout = output
            .results
            .iter()
            .find(|row| row.id == "spotify-logout")
            .expect("logout row");
        assert_eq!(logout.action, ExtensionAction::SpotifyLogout);
        assert!(output.notice.unwrap().contains("Signed in as Ada"));
        assert!(!output.results.iter().any(|row| row.id == "spotify-login"));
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
        assert!(
            parse_spotify_auth_tokens(r#"{"access_token":"a","refresh_token":""}"#)
                .unwrap()
                .refresh_token
                .is_none()
        );
        assert_eq!(
            parse_spotify_profile(r#"{"display_name":"  Ada  "}"#).unwrap(),
            Some("Ada".to_owned())
        );
        assert_eq!(parse_spotify_profile("{}").unwrap(), None);
        assert!(parse_spotify_profile("not json").is_err());
    }

    #[test]
    fn remote_plans_respect_categories_and_links() {
        assert_eq!(
            remote_plan("Daft Punk"),
            Some(SpotifySearch::All("Daft Punk".to_owned()))
        );
        assert_eq!(
            remote_plan("tracks Daft Punk"),
            Some(SpotifySearch::Tracks("Daft Punk".to_owned()))
        );
        assert_eq!(
            remote_plan("albums Discovery"),
            Some(SpotifySearch::Albums("Discovery".to_owned()))
        );
        assert_eq!(
            remote_plan("artists Nora En Pure"),
            Some(SpotifySearch::Artists("Nora En Pure".to_owned()))
        );
        assert_eq!(
            remote_plan("playlists focus"),
            Some(SpotifySearch::Playlists("focus".to_owned()))
        );
        assert_eq!(
            remote_plan("tracks"),
            Some(SpotifySearch::All("tracks".to_owned()))
        );
        assert!(remote_plan("").is_none());
        assert!(remote_plan("https://open.spotify.com/track/abc").is_none());
        let url = spotify_search_url(&SpotifySearch::Tracks("Daft Punk".to_owned()));
        assert_eq!(
            url,
            "https://api.spotify.com/v1/search?q=Daft%20Punk&type=track&limit=6"
        );
        let all = spotify_search_url(&SpotifySearch::All("x".to_owned()));
        assert!(all.contains("type=track,album,artist,playlist"));
    }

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
    fn searches_are_percent_encoded_for_app_and_web() {
        let output = sample_query("Daft Punk");
        assert_eq!(
            output.results[0].action,
            ExtensionAction::OpenUri {
                uri: "spotify:search:Daft%20Punk".to_owned()
            }
        );
        assert_eq!(
            output.results[1].action,
            ExtensionAction::OpenUrl {
                url: "https://open.spotify.com/search/Daft%20Punk".to_owned()
            }
        );
        let tracks = sample_query("tracks Daft Punk");
        assert!(matches!(
            &tracks.results[0].action,
            ExtensionAction::OpenUri { uri } if uri == "spotify:search:Daft%20Punk"
        ));
    }

    #[test]
    fn spotify_links_are_normalized() {
        let output = sample_query("https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT?si=abc");
        assert_eq!(
            output.results[0].action,
            ExtensionAction::OpenUri {
                uri: "spotify:track:4cOdK2wGLETKBW3PvgPWqT".to_owned()
            }
        );
        assert_eq!(
            output.results[1].action,
            ExtensionAction::OpenUrl {
                url: "https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT".to_owned()
            }
        );
        let intl = sample_query("https://open.spotify.com/intl-de/album/abc123");
        assert!(matches!(
            &intl.results[0].action,
            ExtensionAction::OpenUri { uri } if uri == "spotify:album:abc123"
        ));
        let uri = sample_query("spotify:artist:abc123");
        assert!(matches!(
            &uri.results[1].action,
            ExtensionAction::OpenUrl { url } if url == "https://open.spotify.com/artist/abc123"
        ));
    }

    #[test]
    fn invalid_links_are_not_opened() {
        let output = sample_query("spotify:file:/etc/passwd");
        assert!(output.results.is_empty());
        assert!(output.notice.is_some());
        let bad = sample_query("https://open.spotify.com/unknown/abc");
        assert!(bad.results.is_empty());
    }

    #[test]
    fn parses_search_tracks_albums_artists_and_playlists() {
        let body = r#"{
            "tracks": { "items": [{
                "id": "4cOdK2wGLETKBW3PvgPWqT",
                "name": "Never Gonna Give You Up",
                "uri": "spotify:track:4cOdK2wGLETKBW3PvgPWqT",
                "duration_ms": 213573,
                "popularity": 80,
                "external_urls": { "spotify": "https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT" },
                "artists": [{ "name": "Rick Astley" }],
                "album": { "name": "Whenever You Need Somebody", "release_date": "1987-11-12" }
            }]},
            "albums": { "items": [{
                "id": "album1",
                "name": "Discovery",
                "uri": "spotify:album:album1",
                "album_type": "album",
                "release_date": "2001-03-12",
                "total_tracks": 14,
                "external_urls": { "spotify": "https://open.spotify.com/album/album1" },
                "artists": [{ "name": "Daft Punk" }]
            }]},
            "artists": { "items": [{
                "id": "artist1",
                "name": "Daft Punk",
                "uri": "spotify:artist:artist1",
                "followers": { "total": 12345678 },
                "genres": ["french house", "electronic"],
                "external_urls": { "spotify": "https://open.spotify.com/artist/artist1" }
            }]},
            "playlists": { "items": [{
                "id": "list1",
                "name": "Focus",
                "uri": "spotify:playlist:list1",
                "description": "Deep work",
                "owner": { "display_name": "ansa" },
                "tracks": { "total": 42 },
                "external_urls": { "spotify": "https://open.spotify.com/playlist/list1" }
            }]}
        }"#;
        let (rows, notice) =
            parse_spotify_search(&SpotifySearch::All("mix".to_owned()), body).unwrap();
        assert!(notice.is_none());
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].badge, "track");
        assert_eq!(rows[0].title, "Never Gonna Give You Up");
        assert!(rows[0].subtitle.contains("Rick Astley"));
        assert!(rows[0].detail.contains("Duration 3:33"));
        assert_eq!(rows[0].section.as_deref(), Some("Tracks"));
        assert_eq!(rows[0].secondary_actions.len(), 2);
        assert_eq!(
            rows[0].action,
            ExtensionAction::OpenUri {
                uri: "spotify:track:4cOdK2wGLETKBW3PvgPWqT".to_owned()
            }
        );
        assert_eq!(rows[1].badge, "album");
        assert_eq!(rows[2].badge, "artist");
        assert!(rows[2].subtitle.contains("12345678 followers"));
        assert_eq!(rows[3].badge, "playlist");
        assert!(rows[3].subtitle.contains("by ansa · 42 tracks"));

        let (tracks, _) =
            parse_spotify_search(&SpotifySearch::Tracks("rick".to_owned()), body).unwrap();
        assert_eq!(tracks.len(), 1);
        let (empty, notice) =
            parse_spotify_search(&SpotifySearch::Albums("zzzz".to_owned()), "{}").unwrap();
        assert!(empty.is_empty());
        assert!(notice.unwrap().contains("No Spotify albums"));
        let error = parse_spotify_search(
            &SpotifySearch::Tracks("x".to_owned()),
            r#"{"error":{"message":"Invalid access token"}}"#,
        )
        .unwrap_err();
        assert!(error.contains("Invalid access token"));
    }
}
