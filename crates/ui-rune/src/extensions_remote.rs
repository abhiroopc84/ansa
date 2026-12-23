//! Network worker for first-party extension remote actions.
//!
//! Every request runs on a spawned worker thread, never on Rune's render path.
//! GitHub uses `api.github.com` with an optional token from
//! `ANSA_GITHUB_TOKEN` or `gh auth token`; Spotify catalog search uses the
//! Client Credentials flow with `ANSA_SPOTIFY_CLIENT_ID` and
//! `ANSA_SPOTIFY_CLIENT_SECRET` (tokens cached only in memory). Bodies are
//! bounded, timeouts are short, and secrets are never logged or stored.

use std::io::Read;
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use ansa_extensions::{
    ExtensionResult, GithubLoad, RemoteLoad, SpotifySearch, github_api_url, github_empty_notice,
    parse_github_response, parse_spotify_search, parse_spotify_token, spotify_search_url,
};
use zed_reqwest::blocking::{Client, Response};

const MAX_GITHUB_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_SPOTIFY_BODY_BYTES: usize = 4 * 1024 * 1024;
const MAX_TOKEN_BODY_BYTES: usize = 64 * 1024;
const TOKEN_CACHE_TTL: Duration = Duration::from_secs(3000);
const GITHUB_TOKEN_CACHE_TTL: Duration = Duration::from_secs(300);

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

fn spotify_token(client: &Client) -> Result<String, String> {
    let cache = spotify_token_cache();
    if let Ok(guard) = cache.lock()
        && let Some((token, at)) = guard.as_ref()
        && at.elapsed() < TOKEN_CACHE_TTL
    {
        return Ok(token.clone());
    }
    let credentials = spotify_credentials().ok_or_else(|| {
        "Spotify search needs ANSA_SPOTIFY_CLIENT_ID and ANSA_SPOTIFY_CLIENT_SECRET.".to_owned()
    })?;
    let response = client
        .post("https://accounts.spotify.com/api/token")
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

fn fetch_spotify(search: &SpotifySearch) -> RemoteOutcome {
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
        let token = match spotify_token(&client) {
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
            clear_spotify_token();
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
pub(crate) fn fetch_remote(load: &RemoteLoad) -> RemoteOutcome {
    match load {
        RemoteLoad::Github(load) => fetch_github(load),
        RemoteLoad::Spotify(search) => fetch_spotify(search),
    }
}
