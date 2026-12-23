//! GitHub: quick-open rows, browser fallbacks and typed GitHub REST API
//! parsing. All network calls happen in the desktop shell; this module only
//! builds request URLs and turns JSON responses into inert results.

use serde_json::Value;

use crate::templates::{is_valid_https_url, percent_encode, truncate_chars};
use crate::{
    ExtensionAction, ExtensionOutput, ExtensionResult, ExtensionSecondaryAction, GithubLoad,
    RemoteLoad,
};

fn is_valid_owner(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 39
        && value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && value
            .bytes()
            .last()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

fn is_valid_repo(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 100
        && !matches!(value, "." | "..")
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn open_row(
    id: impl Into<String>,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    url: String,
    detail: impl Into<String>,
    section: Option<&str>,
) -> ExtensionResult {
    debug_assert!(is_valid_https_url(&url), "invalid GitHub URL: {url}");
    ExtensionResult {
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        badge: "open".to_owned(),
        detail: detail.into(),
        target: url.clone(),
        swatch: None,
        section: section.map(str::to_owned),
        action: ExtensionAction::OpenUrl { url },
        secondary_actions: Vec::new(),
    }
}

fn remote_row(
    id: impl Into<String>,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    load: GithubLoad,
    detail: impl Into<String>,
) -> ExtensionResult {
    let label = load.label();
    ExtensionResult {
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        badge: "fetch".to_owned(),
        detail: detail.into(),
        target: label,
        swatch: None,
        section: None,
        action: ExtensionAction::Remote {
            load: RemoteLoad::Github(load),
        },
        secondary_actions: Vec::new(),
    }
}

fn search_url(query: &str, kind: &str) -> String {
    format!(
        "https://github.com/search?q={}&type={kind}",
        percent_encode(query)
    )
}

fn display_query(query: &str) -> String {
    truncate_chars(query, 48)
}

fn hub_output() -> ExtensionOutput {
    let mut rows = vec![
        remote_row(
            "my-pulls",
            "My Pull Requests",
            "Pull requests you created, reviewed or were involved in",
            GithubLoad::MyPullRequests,
            "Fetches pull requests involving @me from the GitHub API. Requires a GitHub token: set ANSA_GITHUB_TOKEN, or install GitHub CLI and run `gh auth login`.",
        ),
        remote_row(
            "my-issues",
            "My Issues",
            "Issues you created, commented on or were assigned to",
            GithubLoad::MyIssues,
            "Fetches issues involving @me from the GitHub API. Requires a GitHub token: set ANSA_GITHUB_TOKEN, or install GitHub CLI and run `gh auth login`.",
        ),
        remote_row(
            "notifications",
            "Notifications",
            "Unread mentions, reviews and assignments",
            GithubLoad::Notifications,
            "Fetches your unread notifications from the GitHub API. Requires a GitHub token with notifications access: set ANSA_GITHUB_TOKEN, or run `gh auth login`.",
        ),
        remote_row(
            "my-repos",
            "My Repositories",
            "Repositories you own or collaborate on, most recently updated first",
            GithubLoad::MyRepositories,
            "Fetches your repositories from the GitHub API. Requires a GitHub token: set ANSA_GITHUB_TOKEN, or run `gh auth login`.",
        ),
    ];
    for row in &mut rows {
        row.section = Some("Your GitHub".to_owned());
    }
    for (id, title, subtitle, url, detail) in [
        (
            "home",
            "Open GitHub",
            "github.com",
            "https://github.com/",
            "Open the GitHub home page in your browser.",
        ),
        (
            "browser-notifications",
            "Notifications in browser",
            "github.com/notifications",
            "https://github.com/notifications",
            "Open your GitHub notifications inbox in the browser.",
        ),
        (
            "browser-pulls",
            "Your pull requests in browser",
            "github.com/pulls",
            "https://github.com/pulls",
            "Open your pull requests dashboard in the browser.",
        ),
        (
            "browser-issues",
            "Your issues in browser",
            "github.com/issues",
            "https://github.com/issues",
            "Open your issues dashboard in the browser.",
        ),
        (
            "trending",
            "Trending repositories",
            "See what the GitHub community is building",
            "https://github.com/trending",
            "Open GitHub Trending in your browser.",
        ),
        (
            "new",
            "New repository",
            "Create a repository on GitHub",
            "https://github.com/new",
            "Open the new repository form on GitHub in your browser.",
        ),
    ] {
        rows.push(open_row(
            id,
            title,
            subtitle,
            url.to_owned(),
            detail,
            Some("Open in browser"),
        ));
    }
    ExtensionOutput {
        results: rows,
        notice: Some(
            "Type to search repositories (results load from the GitHub API). Use issues, prs, users or code before a search term. My … and Notifications need ANSA_GITHUB_TOKEN or GitHub CLI auth."
                .to_owned(),
        ),
    }
}

fn parse_repo_shorthand(input: &str) -> Result<Option<(String, String, Option<u64>)>, String> {
    let (main, issue) = match input.split_once('#') {
        Some((main, issue)) => {
            if issue.is_empty() || issue.len() > 9 || !issue.bytes().all(|b| b.is_ascii_digit()) {
                return Err(
                    "Issue and pull request numbers must be digits, e.g. owner/repo#123."
                        .to_owned(),
                );
            }
            let number = issue
                .parse::<u64>()
                .map_err(|_| "That issue number is too large.".to_owned())?;
            if number == 0 {
                return Err("Issue and pull request numbers start at 1.".to_owned());
            }
            (main, Some(number))
        }
        None => (input, None),
    };
    let main = main.trim_end_matches('/');
    if !main.contains('/') {
        if issue.is_some() {
            return Err("Use owner/repo#123, for example ansalabs/ansa#1.".to_owned());
        }
        return Ok(None);
    }
    let segments: Vec<&str> = main.split('/').collect();
    if segments.len() != 2 {
        return Err(
            "Use owner/repo, for example ansalabs/ansa. Type a search without a slash to search GitHub."
                .to_owned(),
        );
    }
    let (owner, repo) = (segments[0], segments[1]);
    if !is_valid_owner(owner) || !is_valid_repo(repo) {
        return Err(
            "Repository names use owner/repo with letters, digits, '.', '_' or '-'. Exclude the .git suffix."
                .to_owned(),
        );
    }
    Ok(Some((owner.to_owned(), repo.to_owned(), issue)))
}

fn normalize_url_input(input: &str) -> Option<&str> {
    let lower = input.to_ascii_lowercase();
    for prefix in [
        "https://github.com/",
        "http://github.com/",
        "https://www.github.com/",
        "http://www.github.com/",
        "github.com/",
        "www.github.com/",
    ] {
        if lower.starts_with(prefix) {
            return Some(input[prefix.len()..].trim_end_matches('/'));
        }
    }
    None
}

enum Interpret {
    Hub,
    Direct(ExtensionOutput),
    Remote(GithubLoad),
    Error(String),
}

fn interpret(raw: &str) -> Interpret {
    let input = raw.trim();
    if input.is_empty() {
        return Interpret::Hub;
    }
    let lower = input.to_ascii_lowercase();
    // Exact command words load a personal or notification list.
    match lower.as_str() {
        "pulls" | "prs" | "my prs" | "my pulls" | "my pull requests" => {
            return Interpret::Remote(GithubLoad::MyPullRequests);
        }
        "issues" | "my issues" => return Interpret::Remote(GithubLoad::MyIssues),
        "notifications" | "my notifications" => {
            return Interpret::Remote(GithubLoad::Notifications);
        }
        "repos" | "my repos" | "my repositories" => {
            return Interpret::Remote(GithubLoad::MyRepositories);
        }
        _ => {}
    }
    let input = input.trim_end_matches('/');
    let input = normalize_url_input(input).unwrap_or(input);

    if let Some(username) = input.strip_prefix('@') {
        let username = username.trim_end_matches('/');
        if !is_valid_owner(username) {
            return Interpret::Error(
                "GitHub usernames use letters, digits and hyphens (up to 39 characters)."
                    .to_owned(),
            );
        }
        let profile = format!("https://github.com/{username}");
        let repos = format!("https://github.com/{username}?tab=repositories");
        return Interpret::Direct(ExtensionOutput {
            results: vec![
                open_row(
                    "profile",
                    format!("Open @{username} on GitHub"),
                    "User profile",
                    profile.clone(),
                    format!("Open {profile} in your browser."),
                    None,
                ),
                open_row(
                    "repos",
                    format!("Repositories by @{username}"),
                    "GitHub repositories tab",
                    repos.clone(),
                    format!("Open {repos} in your browser."),
                    None,
                ),
            ],
            notice: None,
        });
    }

    match parse_repo_shorthand(input) {
        Ok(Some((owner, repo, issue))) => {
            let base = format!("https://github.com/{owner}/{repo}");
            let clone = format!("{base}.git");
            let mut results = Vec::new();
            if let Some(number) = issue {
                let target = format!("{base}/issues/{number}");
                results.push(open_row(
                    "issue",
                    format!("Open {owner}/{repo} #{number}"),
                    "Issue or pull request",
                    target.clone(),
                    format!("Open {target} in your browser."),
                    None,
                ));
            }
            let mut repo_row = open_row(
                "repo",
                format!("Open {owner}/{repo}"),
                "GitHub repository",
                base.clone(),
                format!(
                    "Open {base} in your browser.\nClone URL: {clone}\nCtrl K copies the clone URL or opens the repository's issues and pull requests."
                ),
                None,
            );
            repo_row.secondary_actions = vec![
                ExtensionSecondaryAction::new(
                    "Copy Clone URL",
                    ExtensionAction::Copy {
                        text: clone.clone(),
                    },
                ),
                ExtensionSecondaryAction::new(
                    "Open Issues",
                    ExtensionAction::OpenUrl {
                        url: format!("{base}/issues"),
                    },
                ),
                ExtensionSecondaryAction::new(
                    "Open Pull Requests",
                    ExtensionAction::OpenUrl {
                        url: format!("{base}/pulls"),
                    },
                ),
            ];
            results.push(repo_row);
            if issue.is_none() {
                let issues = format!("{base}/issues");
                let pulls = format!("{base}/pulls");
                results.push(open_row(
                    "repo-issues",
                    format!("Issues in {owner}/{repo}"),
                    "GitHub issues",
                    issues.clone(),
                    format!("Open {issues} in your browser."),
                    None,
                ));
                results.push(open_row(
                    "repo-pulls",
                    format!("Pull requests in {owner}/{repo}"),
                    "GitHub pull requests",
                    pulls.clone(),
                    format!("Open {pulls} in your browser."),
                    None,
                ));
            }
            Interpret::Direct(ExtensionOutput {
                results,
                notice: None,
            })
        }
        Ok(None) => {
            if let Some((head, rest)) = input.split_once(char::is_whitespace) {
                let rest = rest.trim();
                let head = head.to_ascii_lowercase();
                let load: Option<fn(String) -> GithubLoad> = match head.as_str() {
                    "repos" | "repo" | "repositories" => Some(GithubLoad::SearchRepositories),
                    "issue" | "issues" => Some(GithubLoad::SearchIssues),
                    "pr" | "prs" | "pull" | "pulls" | "pull-requests" => {
                        Some(GithubLoad::SearchPullRequests)
                    }
                    "user" | "users" | "people" => Some(GithubLoad::SearchUsers),
                    "code" => Some(GithubLoad::SearchCode),
                    _ => None,
                };
                if let Some(make) = load {
                    if rest.is_empty() {
                        return Interpret::Error(format!(
                            "Type a search term after {head}, for example `{head} rust`."
                        ));
                    }
                    return Interpret::Remote(make(rest.to_owned()));
                }
            }
            Interpret::Remote(GithubLoad::SearchRepositories(input.to_owned()))
        }
        Err(message) => Interpret::Error(message),
    }
}

/// Remote plan used by the desktop shell to schedule an automatic API search.
pub fn remote_plan(input: &str) -> Option<GithubLoad> {
    match interpret(input) {
        Interpret::Remote(load) => Some(load),
        _ => None,
    }
}

fn browser_fallback_rows(load: &GithubLoad) -> Vec<ExtensionResult> {
    let (id, title, subtitle, url) = match load {
        GithubLoad::SearchRepositories(query) => (
            "web-search",
            format!(
                "Search repositories for “{}” in browser",
                display_query(query)
            ),
            "github.com/search?type=repositories",
            search_url(query, "repositories"),
        ),
        GithubLoad::SearchIssues(query) => (
            "web-search",
            format!("Search issues for “{}” in browser", display_query(query)),
            "github.com/search?type=issues",
            search_url(query, "issues"),
        ),
        GithubLoad::SearchPullRequests(query) => (
            "web-search",
            format!(
                "Search pull requests for “{}” in browser",
                display_query(query)
            ),
            "github.com/search?type=pullrequests",
            search_url(query, "pullrequests"),
        ),
        GithubLoad::SearchUsers(query) => (
            "web-search",
            format!("Search users for “{}” in browser", display_query(query)),
            "github.com/search?type=users",
            search_url(query, "users"),
        ),
        GithubLoad::SearchCode(query) => (
            "web-search",
            format!("Search code for “{}” in browser", display_query(query)),
            "github.com/search?type=code",
            search_url(query, "code"),
        ),
        GithubLoad::MyPullRequests => (
            "web-pulls",
            "Your pull requests in browser".to_owned(),
            "github.com/pulls",
            "https://github.com/pulls".to_owned(),
        ),
        GithubLoad::MyIssues => (
            "web-issues",
            "Your issues in browser".to_owned(),
            "github.com/issues",
            "https://github.com/issues".to_owned(),
        ),
        GithubLoad::Notifications => (
            "web-notifications",
            "Notifications in browser".to_owned(),
            "github.com/notifications",
            "https://github.com/notifications".to_owned(),
        ),
        GithubLoad::MyRepositories => (
            "web-repos",
            "Your repositories in browser".to_owned(),
            "github.com/dashboard",
            "https://github.com/dashboard".to_owned(),
        ),
    };
    vec![open_row(
        id,
        title,
        subtitle,
        url.clone(),
        format!("Open {url} in your browser instead of using the GitHub API."),
        Some("Open in browser"),
    )]
}

fn remote_fallback(load: &GithubLoad, error: Option<&str>) -> ExtensionOutput {
    let mut rows = vec![remote_row(
        "api-search",
        format!("Search GitHub for {}", load.label()),
        if error.is_some() {
            "Retry the GitHub API request"
        } else {
            "GitHub API · press Enter to retry"
        },
        load.clone(),
        if load.needs_token() {
            "Fetches this list from api.github.com. Requires a token: set ANSA_GITHUB_TOKEN or authenticate GitHub CLI with `gh auth login`."
        } else {
            "Fetches live results from api.github.com. Searches without a token are rate-limited by GitHub."
        },
    )];
    rows[0].section = Some("Search".to_owned());
    rows.extend(browser_fallback_rows(load));
    ExtensionOutput {
        results: rows,
        notice: Some(error.map_or_else(
            || "Type to search GitHub, or Enter to retry the API request. Browser results are available below.".to_owned(),
            str::to_owned,
        )),
    }
}

/// Runs the GitHub extension's local query surface. Remote loads are scheduled
/// by the shell through [`remote_plan`] or executed via `Remote` actions.
pub fn query(input: &str) -> ExtensionOutput {
    match interpret(input) {
        Interpret::Hub => hub_output(),
        Interpret::Direct(output) => output,
        Interpret::Error(message) => ExtensionOutput {
            results: Vec::new(),
            notice: Some(message),
        },
        Interpret::Remote(load) => remote_fallback(&load, None),
    }
}

/// Builds the GitHub REST API URL for a remote load.
pub fn github_api_url(load: &GithubLoad) -> Result<String, String> {
    let url = match load {
        GithubLoad::SearchRepositories(query) => {
            require_query(query)?;
            format!(
                "https://api.github.com/search/repositories?q={}&per_page=20",
                percent_encode(query.trim())
            )
        }
        GithubLoad::SearchIssues(query) => {
            require_query(query)?;
            format!(
                "https://api.github.com/search/issues?q={}%20is:issue%20archived:false&per_page=20&sort=updated&order=desc",
                percent_encode(query.trim())
            )
        }
        GithubLoad::SearchPullRequests(query) => {
            require_query(query)?;
            format!(
                "https://api.github.com/search/issues?q={}%20is:pr%20archived:false&per_page=20&sort=updated&order=desc",
                percent_encode(query.trim())
            )
        }
        GithubLoad::SearchUsers(query) => {
            require_query(query)?;
            format!(
                "https://api.github.com/search/users?q={}&per_page=20",
                percent_encode(query.trim())
            )
        }
        GithubLoad::SearchCode(query) => {
            require_query(query)?;
            format!(
                "https://api.github.com/search/code?q={}&per_page=20",
                percent_encode(query.trim())
            )
        }
        GithubLoad::MyPullRequests => {
            "https://api.github.com/search/issues?q=is:pr%20involves:@me%20archived:false&per_page=20&sort=updated&order=desc".to_owned()
        }
        GithubLoad::MyIssues => {
            "https://api.github.com/search/issues?q=is:issue%20involves:@me%20archived:false&per_page=20&sort=updated&order=desc".to_owned()
        }
        GithubLoad::Notifications => {
            "https://api.github.com/notifications?all=false&per_page=20".to_owned()
        }
        GithubLoad::MyRepositories => {
            "https://api.github.com/user/repos?sort=updated&per_page=20&affiliation=owner,collaborator,organization_member".to_owned()
        }
    };
    if is_valid_https_url(&url) {
        Ok(url)
    } else {
        Err("GitHub API URL is invalid.".to_owned())
    }
}

fn require_query(query: &str) -> Result<(), String> {
    if query.trim().is_empty() {
        Err("Type a GitHub search term first.".to_owned())
    } else {
        Ok(())
    }
}

fn string<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn number(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn date<'a>(value: &'a Value, key: &str) -> &'a str {
    let raw = string(value, key);
    raw.get(..10).unwrap_or(raw)
}

fn compact_number(value: u64) -> String {
    if value >= 1_000_000 {
        format!("{:.1}m", value as f64 / 1_000_000.0)
    } else if value >= 1_000 {
        format!("{:.1}k", value as f64 / 1_000.0)
    } else {
        value.to_string()
    }
}

fn repo_from_api_url(url: &str) -> String {
    let parts: Vec<&str> = url.trim_end_matches('/').rsplit('/').take(2).collect();
    if parts.len() == 2 {
        format!("{}/{}", parts[1], parts[0])
    } else {
        "GitHub".to_owned()
    }
}

fn parse_repos(value: &Value) -> Vec<ExtensionResult> {
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let Some(items) = items else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let full_name = string(item, "full_name");
            let html_url = string(item, "html_url");
            if full_name.is_empty() || !is_valid_https_url(html_url) {
                return None;
            }
            let description = string(item, "description");
            let language = string(item, "language");
            let updated = date(item, "updated_at");
            let stars = number(item, "stargazers_count");
            let forks = number(item, "forks_count");
            let open_issues = number(item, "open_issues_count");
            let archived = item
                .get("archived")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let fork = item.get("fork").and_then(Value::as_bool).unwrap_or(false);
            let clone = item
                .get("clone_url")
                .and_then(Value::as_str)
                .filter(|url| is_valid_https_url(url))
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{html_url}.git"));
            let topics: Vec<&str> = item
                .get("topics")
                .and_then(Value::as_array)
                .map(|topics| topics.iter().filter_map(Value::as_str).take(6).collect())
                .unwrap_or_default();
            let mut detail = String::new();
            if !description.trim().is_empty() {
                detail.push_str(description.trim());
                detail.push('\n');
            }
            detail.push_str(&format!(
                "★ {} · Forks {} · {} · {} open issues\nUpdated {}",
                compact_number(stars),
                compact_number(forks),
                if language.is_empty() {
                    "Unknown language"
                } else {
                    language
                },
                compact_number(open_issues),
                updated
            ));
            if archived {
                detail.push_str(" · Archived");
            }
            if fork {
                detail.push_str(" · Fork");
            }
            if !topics.is_empty() {
                detail.push_str(&format!("\nTopics: {}", topics.join(", ")));
            }
            detail.push_str(&format!("\nClone: {clone}"));
            let subtitle = if description.trim().is_empty() {
                format!(
                    "★ {} · {}",
                    compact_number(stars),
                    if language.is_empty() {
                        "Repository"
                    } else {
                        language
                    }
                )
            } else {
                format!(
                    "★ {} · {} · {}",
                    compact_number(stars),
                    if language.is_empty() {
                        "Repository"
                    } else {
                        language
                    },
                    truncate_chars(description.trim(), 96)
                )
            };
            let base = html_url.trim_end_matches('/').to_owned();
            Some(ExtensionResult {
                id: format!("repo-{}", full_name.to_ascii_lowercase()),
                title: full_name.to_owned(),
                subtitle,
                badge: "repo".to_owned(),
                detail,
                target: html_url.to_owned(),
                swatch: None,
                section: Some("Repositories".to_owned()),
                action: ExtensionAction::OpenUrl {
                    url: html_url.to_owned(),
                },
                secondary_actions: vec![
                    ExtensionSecondaryAction::new(
                        "Copy Clone URL",
                        ExtensionAction::Copy {
                            text: clone.clone(),
                        },
                    ),
                    ExtensionSecondaryAction::new(
                        "Open Issues",
                        ExtensionAction::OpenUrl {
                            url: format!("{base}/issues"),
                        },
                    ),
                    ExtensionSecondaryAction::new(
                        "Open Pull Requests",
                        ExtensionAction::OpenUrl {
                            url: format!("{base}/pulls"),
                        },
                    ),
                ],
            })
        })
        .collect()
}

fn parse_issues(value: &Value, force_pull: bool) -> Vec<ExtensionResult> {
    let Some(items) = value.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let html_url = string(item, "html_url");
            if !is_valid_https_url(html_url) {
                return None;
            }
            let raw_title = string(item, "title");
            let number_value = number(item, "number");
            let repo = repo_from_api_url(string(item, "repository_url"));
            let is_pr = force_pull || item.get("pull_request").is_some_and(|value| !value.is_null());
            let state = string(item, "state");
            let author = item
                .get("user")
                .map(|user| string(user, "login"))
                .unwrap_or_default();
            let updated = date(item, "updated_at");
            let comments = number(item, "comments");
            let labels: Vec<&str> = item
                .get("labels")
                .and_then(Value::as_array)
                .map(|labels| {
                    labels
                        .iter()
                        .filter_map(|label| label.get("name").and_then(Value::as_str))
                        .take(6)
                        .collect()
                })
                .unwrap_or_default();
            let mut detail = format!(
                "Repository: {repo}\nState: {state} · Author: @{author} · Updated {updated}\nComments: {comments}"
            );
            if !labels.is_empty() {
                detail.push_str(&format!("\nLabels: {}", labels.join(", ")));
            }
            detail.push_str(&format!("\n{html_url}"));
            let mut secondary = vec![];
            if number_value > 0 && repo.contains('/') {
                secondary.push(ExtensionSecondaryAction::new(
                    "Copy Reference",
                    ExtensionAction::Copy {
                        text: format!("{repo}#{number_value}"),
                    },
                ));
            }
            if repo.contains('/') {
                secondary.push(ExtensionSecondaryAction::new(
                    "Open Repository",
                    ExtensionAction::OpenUrl {
                        url: format!("https://github.com/{repo}"),
                    },
                ));
            }
            Some(ExtensionResult {
                id: format!("issue-{repo}-{number_value}"),
                title: format!("#{number_value} {}", truncate_chars(raw_title, 160)),
                subtitle: format!("{repo} · {state} · @{author} · updated {updated}"),
                badge: if is_pr { "pr" } else { "issue" }.to_owned(),
                detail,
                target: html_url.to_owned(),
                swatch: None,
                section: Some(
                    if is_pr { "Pull requests" } else { "Issues" }.to_owned(),
                ),
                action: ExtensionAction::OpenUrl {
                    url: html_url.to_owned(),
                },
                secondary_actions: secondary,
            })
        })
        .collect()
}

fn parse_users(value: &Value) -> Vec<ExtensionResult> {
    let Some(items) = value.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let login = string(item, "login");
            let html_url = string(item, "html_url");
            if login.is_empty() || !is_valid_https_url(html_url) {
                return None;
            }
            let kind = string(item, "type");
            let kind = if kind.is_empty() { "User" } else { kind };
            let base = html_url.trim_end_matches('/').to_owned();
            Some(ExtensionResult {
                id: format!("user-{}", login.to_ascii_lowercase()),
                title: format!("@{login}"),
                subtitle: format!("{kind} · GitHub profile"),
                badge: "user".to_owned(),
                detail: format!("Open {html_url} in your browser."),
                target: html_url.to_owned(),
                swatch: None,
                section: Some("Users".to_owned()),
                action: ExtensionAction::OpenUrl {
                    url: html_url.to_owned(),
                },
                secondary_actions: vec![ExtensionSecondaryAction::new(
                    "Open Repositories",
                    ExtensionAction::OpenUrl {
                        url: format!("{base}?tab=repositories"),
                    },
                )],
            })
        })
        .collect()
}

fn parse_code(value: &Value) -> Vec<ExtensionResult> {
    let Some(items) = value.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let html_url = string(item, "html_url");
            if !is_valid_https_url(html_url) {
                return None;
            }
            let name = string(item, "name");
            let path = string(item, "path");
            let repo = item
                .get("repository")
                .map(|repo| string(repo, "full_name"))
                .unwrap_or_default();
            Some(ExtensionResult {
                id: format!("code-{}", truncate_chars(&format!("{repo}-{path}"), 64)),
                title: if name.is_empty() {
                    path.to_owned()
                } else {
                    name.to_owned()
                },
                subtitle: format!("{repo} · {path}"),
                badge: "code".to_owned(),
                detail: format!("Open {path} in {repo} on GitHub.\n{html_url}"),
                target: html_url.to_owned(),
                swatch: None,
                section: Some("Code".to_owned()),
                action: ExtensionAction::OpenUrl {
                    url: html_url.to_owned(),
                },
                secondary_actions: vec![ExtensionSecondaryAction::new(
                    "Copy Path",
                    ExtensionAction::Copy {
                        text: path.to_owned(),
                    },
                )],
            })
        })
        .collect()
}

fn notification_web_url(repo_html: &str, subject_url: &str) -> String {
    if let Some(rest) = subject_url.strip_prefix("https://api.github.com/repos/") {
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() >= 4 {
            let kind = match parts[2] {
                "pulls" => Some("pull"),
                "issues" => Some("issues"),
                "commits" => Some("commit"),
                "discussions" => Some("discussions"),
                _ => None,
            };
            if let Some(kind) = kind {
                return format!(
                    "https://github.com/{}/{}/{}/{}",
                    parts[0], parts[1], kind, parts[3]
                );
            }
            if parts[2] == "releases" {
                return format!("https://github.com/{}/{}/releases", parts[0], parts[1]);
            }
        }
    }
    if is_valid_https_url(repo_html) {
        repo_html.to_owned()
    } else {
        String::new()
    }
}

fn parse_notifications(value: &Value) -> Vec<ExtensionResult> {
    let Some(items) = value.as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let subject = item.get("subject")?;
            let repo = item.get("repository")?;
            let repo_name = string(repo, "full_name");
            let repo_html = string(repo, "html_url");
            let title = string(subject, "title");
            if title.trim().is_empty() {
                return None;
            }
            let web = notification_web_url(repo_html, string(subject, "url"));
            if web.is_empty() {
                return None;
            }
            let unread = item.get("unread").and_then(Value::as_bool).unwrap_or(false);
            let reason = string(item, "reason");
            let kind = string(subject, "type");
            let updated = date(item, "updated_at");
            let mut secondary = Vec::new();
            if is_valid_https_url(repo_html) {
                secondary.push(ExtensionSecondaryAction::new(
                    "Open Repository",
                    ExtensionAction::OpenUrl {
                        url: repo_html.to_owned(),
                    },
                ));
            }
            Some(ExtensionResult {
                id: format!("notification-{}", string(item, "id")),
                title: truncate_chars(title, 160),
                subtitle: format!(
                    "{} · {} · {repo_name} · {} · {updated}",
                    if unread { "Unread" } else { "Read" },
                    if reason.is_empty() { "notification" } else { reason },
                    if kind.is_empty() { "Update" } else { kind }
                ),
                badge: if unread { "unread" } else { "read" }.to_owned(),
                detail: format!(
                    "Repository: {repo_name}\nType: {kind}\nReason: {reason}\nUpdated: {updated}\n{web}"
                ),
                target: web.clone(),
                swatch: None,
                section: Some("Notifications".to_owned()),
                action: ExtensionAction::OpenUrl { url: web },
                secondary_actions: secondary,
            })
        })
        .collect()
}

/// Parses a GitHub REST API JSON response for the requested load.
pub fn parse_github_response(
    load: &GithubLoad,
    body: &str,
) -> Result<Vec<ExtensionResult>, String> {
    if body.len() > 4 * 1024 * 1024 {
        return Err("GitHub response was too large and was ignored.".to_owned());
    }
    let value: Value = serde_json::from_str(body)
        .map_err(|_| "GitHub returned an unreadable response.".to_owned())?;
    if let Some(message) = value.get("message").and_then(Value::as_str) {
        return Err(format!("GitHub API: {}", truncate_chars(message, 160)));
    }
    let rows = match load {
        GithubLoad::SearchRepositories(_) | GithubLoad::MyRepositories => parse_repos(&value),
        GithubLoad::SearchIssues(_) | GithubLoad::MyIssues => parse_issues(&value, false),
        GithubLoad::SearchPullRequests(_) | GithubLoad::MyPullRequests => {
            parse_issues(&value, true)
        }
        GithubLoad::SearchUsers(_) => parse_users(&value),
        GithubLoad::SearchCode(_) => parse_code(&value),
        GithubLoad::Notifications => parse_notifications(&value),
    };
    Ok(rows)
}

/// Empty-result notice text for a remote load.
pub fn empty_notice(load: &GithubLoad) -> String {
    match load {
        GithubLoad::SearchRepositories(_) => "No repositories matched that search.".to_owned(),
        GithubLoad::SearchIssues(_) | GithubLoad::MyIssues => "No issues found.".to_owned(),
        GithubLoad::SearchPullRequests(_) | GithubLoad::MyPullRequests => {
            "No pull requests found.".to_owned()
        }
        GithubLoad::SearchUsers(_) => "No users matched that search.".to_owned(),
        GithubLoad::SearchCode(_) => "No code matched that search.".to_owned(),
        GithubLoad::Notifications => "No unread notifications. You are all caught up.".to_owned(),
        GithubLoad::MyRepositories => "No repositories found for this account.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_is_a_command_hub() {
        let output = query("");
        assert!(output.notice.is_some());
        assert!(matches!(
            &output.results[0].action,
            ExtensionAction::Remote {
                load: RemoteLoad::Github(GithubLoad::MyPullRequests)
            }
        ));
        assert_eq!(output.results[0].section.as_deref(), Some("Your GitHub"));
        assert!(
            output
                .results
                .iter()
                .any(|row| row.id == "home" && row.section.as_deref() == Some("Open in browser"))
        );
        assert!(remote_plan("").is_none());
    }

    #[test]
    fn repository_shorthand_opens_repo_and_issue_pages() {
        let output = query("ansalabs/ansa");
        assert!(output.notice.is_none());
        assert_eq!(output.results.len(), 3);
        assert_eq!(
            output.results[0].action,
            ExtensionAction::OpenUrl {
                url: "https://github.com/ansalabs/ansa".to_owned()
            }
        );
        assert!(
            output.results[0]
                .secondary_actions
                .iter()
                .any(|action| action.label == "Copy Clone URL"
                    && action.action
                        == ExtensionAction::Copy {
                            text: "https://github.com/ansalabs/ansa.git".to_owned()
                        })
        );
        let issue = query("ansalabs/ansa#42");
        assert_eq!(issue.results.len(), 2);
        assert_eq!(
            issue.results[0].action,
            ExtensionAction::OpenUrl {
                url: "https://github.com/ansalabs/ansa/issues/42".to_owned()
            }
        );
        assert!(remote_plan("ansalabs/ansa").is_none());
    }

    #[test]
    fn pasted_github_urls_are_understood() {
        let output = query("https://github.com/ansalabs/ansa/");
        assert_eq!(output.results.len(), 3);
        assert!(matches!(
            &output.results[0].action,
            ExtensionAction::OpenUrl { url } if url == "https://github.com/ansalabs/ansa"
        ));
    }

    #[test]
    fn profiles_and_searches_route_correctly() {
        let profile = query("@abhiroopc84");
        assert_eq!(profile.results.len(), 2);
        assert_eq!(profile.results[0].title, "Open @abhiroopc84 on GitHub");
        assert!(remote_plan("@abhiroopc84").is_none());

        assert_eq!(
            remote_plan("rust launcher"),
            Some(GithubLoad::SearchRepositories("rust launcher".to_owned()))
        );
        assert_eq!(
            remote_plan("repos tokio"),
            Some(GithubLoad::SearchRepositories("tokio".to_owned()))
        );
        assert_eq!(
            remote_plan("issues memory leak"),
            Some(GithubLoad::SearchIssues("memory leak".to_owned()))
        );
        assert_eq!(
            remote_plan("prs fix"),
            Some(GithubLoad::SearchPullRequests("fix".to_owned()))
        );
        assert_eq!(
            remote_plan("users torvalds"),
            Some(GithubLoad::SearchUsers("torvalds".to_owned()))
        );
        assert_eq!(
            remote_plan("code unsafe block"),
            Some(GithubLoad::SearchCode("unsafe block".to_owned()))
        );
        assert_eq!(
            remote_plan("notifications"),
            Some(GithubLoad::Notifications)
        );
        assert_eq!(remote_plan("prs"), Some(GithubLoad::MyPullRequests));
        assert_eq!(remote_plan("issues "), Some(GithubLoad::MyIssues));

        let search = query("rust launcher");
        assert!(matches!(
            &search.results[0].action,
            ExtensionAction::Remote {
                load: RemoteLoad::Github(GithubLoad::SearchRepositories(_))
            }
        ));
        assert!(search.results.iter().any(|row| row.id == "web-search"));
    }

    #[test]
    fn invalid_repository_syntax_is_reported() {
        for input in [
            "owner/repo#abc",
            "owner/repo#0",
            "a/b/c",
            "bad owner/repo",
            "@bad user",
        ] {
            let output = query(input);
            assert!(output.results.is_empty(), "{input}");
            assert!(output.notice.is_some(), "{input}");
        }
    }

    #[test]
    fn api_urls_are_bounded_and_encoded() {
        let url =
            github_api_url(&GithubLoad::SearchRepositories("rust launcher".to_owned())).unwrap();
        assert_eq!(
            url,
            "https://api.github.com/search/repositories?q=rust%20launcher&per_page=20"
        );
        let issues = github_api_url(&GithubLoad::SearchIssues("a b".to_owned())).unwrap();
        assert!(issues.contains("is:issue") && issues.contains("q=a%20b"));
        assert!(github_api_url(&GithubLoad::SearchRepositories(" ".to_owned())).is_err());
        assert_eq!(
            github_api_url(&GithubLoad::Notifications).unwrap(),
            "https://api.github.com/notifications?all=false&per_page=20"
        );
    }

    #[test]
    fn parses_search_repositories() {
        let body = r#"{
            "total_count": 1,
            "items": [{
                "full_name": "ansalabs/ansa",
                "html_url": "https://github.com/ansalabs/ansa",
                "description": "A keyboard launcher",
                "stargazers_count": 1234,
                "forks_count": 56,
                "language": "Rust",
                "open_issues_count": 7,
                "topics": ["launcher", "rust"],
                "updated_at": "2026-12-20T10:00:00Z",
                "archived": false,
                "fork": false,
                "clone_url": "https://github.com/ansalabs/ansa.git"
            }]
        }"#;
        let rows = parse_github_response(&GithubLoad::SearchRepositories("ansa".to_owned()), body)
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "ansalabs/ansa");
        assert!(rows[0].subtitle.contains("★ 1.2k"));
        assert_eq!(rows[0].section.as_deref(), Some("Repositories"));
        assert!(rows[0].detail.contains("Topics: launcher, rust"));
        assert_eq!(rows[0].secondary_actions.len(), 3);
        assert_eq!(
            rows[0].secondary_actions[0].action,
            ExtensionAction::Copy {
                text: "https://github.com/ansalabs/ansa.git".to_owned()
            }
        );
    }

    #[test]
    fn parses_issues_and_pull_requests() {
        let body = r#"{
            "items": [
                {
                    "number": 12,
                    "title": "Crash on startup",
                    "html_url": "https://github.com/ansalabs/ansa/issues/12",
                    "state": "open",
                    "user": { "login": "octocat" },
                    "updated_at": "2026-12-21T09:00:00Z",
                    "comments": 4,
                    "repository_url": "https://api.github.com/repos/ansalabs/ansa",
                    "labels": [{ "name": "bug" }, { "name": "p1" }]
                },
                {
                    "number": 13,
                    "title": "Fix startup",
                    "html_url": "https://github.com/ansalabs/ansa/pull/13",
                    "state": "closed",
                    "user": { "login": "hubot" },
                    "updated_at": "2026-12-22T09:00:00Z",
                    "comments": 1,
                    "repository_url": "https://api.github.com/repos/ansalabs/ansa",
                    "pull_request": { "url": "https://api.github.com/repos/ansalabs/ansa/pulls/13" }
                }
            ]
        }"#;
        let issues =
            parse_github_response(&GithubLoad::SearchIssues("crash".to_owned()), body).unwrap();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].title, "#12 Crash on startup");
        assert_eq!(issues[0].badge, "issue");
        assert_eq!(issues[0].section.as_deref(), Some("Issues"));
        assert!(
            issues[0]
                .subtitle
                .contains("ansalabs/ansa · open · @octocat")
        );
        assert!(issues[0].detail.contains("Labels: bug, p1"));
        assert_eq!(issues[1].badge, "pr");
        assert_eq!(issues[1].section.as_deref(), Some("Pull requests"));
    }

    #[test]
    fn parses_users_code_and_notifications() {
        let users = parse_github_response(
            &GithubLoad::SearchUsers("octo".to_owned()),
            r#"{"items":[{"login":"octocat","html_url":"https://github.com/octocat","type":"User"}]}"#,
        )
        .unwrap();
        assert_eq!(users[0].title, "@octocat");
        assert_eq!(users[0].secondary_actions[0].label, "Open Repositories");

        let code = parse_github_response(
            &GithubLoad::SearchCode("unsafe".to_owned()),
            r#"{"items":[{"name":"lib.rs","path":"src/lib.rs","html_url":"https://github.com/ansalabs/ansa/blob/main/src/lib.rs","repository":{"full_name":"ansalabs/ansa"}}]}"#,
        )
        .unwrap();
        assert_eq!(code[0].section.as_deref(), Some("Code"));
        assert!(code[0].subtitle.contains("ansalabs/ansa · src/lib.rs"));

        let notifications = parse_github_response(
            &GithubLoad::Notifications,
            r#"[{
                "id": "99",
                "unread": true,
                "reason": "review_requested",
                "updated_at": "2026-12-22T10:00:00Z",
                "subject": {
                    "title": "Add extension host",
                    "type": "PullRequest",
                    "url": "https://api.github.com/repos/ansalabs/ansa/pulls/42"
                },
                "repository": {
                    "full_name": "ansalabs/ansa",
                    "html_url": "https://github.com/ansalabs/ansa"
                }
            }]"#,
        )
        .unwrap();
        assert_eq!(notifications[0].title, "Add extension host");
        assert_eq!(notifications[0].badge, "unread");
        assert_eq!(
            notifications[0].action,
            ExtensionAction::OpenUrl {
                url: "https://github.com/ansalabs/ansa/pull/42".to_owned()
            }
        );
        assert!(notifications[0].detail.contains("review_requested"));
    }

    #[test]
    fn api_error_messages_become_errors() {
        let error = parse_github_response(
            &GithubLoad::Notifications,
            r#"{"message":"Requires authentication"}"#,
        )
        .unwrap_err();
        assert!(error.contains("Requires authentication"));
        assert!(parse_github_response(&GithubLoad::Notifications, "not json").is_err());
    }
}
