//! Homebrew: argv-only commands plus parsers that turn `brew list`,
//! `brew outdated` and `brew search` output into interactive rows.
//!
//! This module only *describes* commands. The launcher executes `Run` actions
//! through the supervised script runner (direct argv, no shell), and the user
//! always sees the exact command before pressing Enter.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use crate::templates::{is_valid_https_url, percent_encode, truncate_chars};
use crate::{
    ExtensionAction, ExtensionOutput, ExtensionResult, ExtensionSecondaryAction, RunOutcome,
};

const FORMULAE_BASE: &str = "https://formulae.brew.sh/";
const BREW_SITE: &str = "https://brew.sh/";

fn executable_name() -> &'static str {
    if cfg!(windows) { "brew.exe" } else { "brew" }
}

fn find_on_path(path_env: Option<&OsStr>) -> Option<PathBuf> {
    let path_env = path_env?;
    let name = executable_name();
    std::env::split_paths(path_env)
        .filter(|directory| !directory.as_os_str().is_empty())
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}

/// Locates Homebrew on `PATH` or in its standard macOS/Linux install
/// locations. Windows installations inside WSL are intentionally not probed:
/// ansa runs natively on Windows and can only execute a native executable.
pub fn discover_brew() -> Option<PathBuf> {
    if let Some(found) = find_on_path(std::env::var_os("PATH").as_deref()) {
        return Some(found);
    }
    if cfg!(windows) {
        return None;
    }
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/brew"),
        PathBuf::from("/usr/local/bin/brew"),
        PathBuf::from("/home/linuxbrew/.linuxbrew/bin/brew"),
        PathBuf::from("/opt/local/bin/brew"),
    ];
    if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        candidates.push(PathBuf::from(home).join(".linuxbrew/bin/brew"));
    }
    candidates.into_iter().find(|candidate| candidate.is_file())
}

fn valid_package(value: &str) -> bool {
    (1..=80).contains(&value.len())
        && value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'@' | b'+' | b'_' | b'.' | b'-')
        })
}

fn valid_search(value: &str) -> bool {
    let value = value.trim();
    (1..=80).contains(&value.len()) && !value.chars().any(|character| character.is_control())
}

fn run_action(program: &Path, args: &[&str], outcome: RunOutcome) -> ExtensionAction {
    ExtensionAction::Run {
        program: program.to_path_buf(),
        args: args.iter().map(|argument| (*argument).to_owned()).collect(),
        label: String::new(),
        outcome,
    }
}

#[allow(clippy::too_many_arguments)]
fn command_row(
    id: impl Into<String>,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    badge: &str,
    section: Option<&str>,
    program: &Path,
    args: &[&str],
    outcome: RunOutcome,
    detail: impl Into<String>,
) -> ExtensionResult {
    let action = run_action(program, args, outcome);
    let target = action.target();
    ExtensionResult {
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        badge: badge.to_owned(),
        detail: detail.into(),
        target,
        swatch: None,
        section: section.map(str::to_owned),
        action,
        secondary_actions: Vec::new(),
    }
}

fn run_secondary(
    label: impl Into<String>,
    program: &Path,
    args: &[&str],
    outcome: RunOutcome,
) -> ExtensionSecondaryAction {
    ExtensionSecondaryAction::new(label, run_action(program, args, outcome))
}

fn open_secondary(label: impl Into<String>, url: String) -> ExtensionSecondaryAction {
    debug_assert!(is_valid_https_url(&url), "invalid Homebrew URL: {url}");
    ExtensionSecondaryAction::new(label, ExtensionAction::OpenUrl { url })
}

fn open_row(
    id: impl Into<String>,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    section: Option<&str>,
    url: String,
    detail: impl Into<String>,
) -> ExtensionResult {
    debug_assert!(is_valid_https_url(&url), "invalid Homebrew URL: {url}");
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

fn formula_url(package: &str, cask: bool) -> String {
    format!(
        "{FORMULAE_BASE}{}/{}",
        if cask { "cask" } else { "formula" },
        percent_encode(package)
    )
}

fn site_row() -> ExtensionResult {
    open_row(
        "brew-site",
        "Open brew.sh",
        "Homebrew website and installation instructions",
        Some("Open"),
        BREW_SITE.to_owned(),
        "Opens the Homebrew website in your browser.",
    )
}

fn missing_brew_output(first_token: Option<&str>) -> ExtensionOutput {
    let mut results = vec![site_row()];
    if let Some(package) = first_token.filter(|package| valid_package(package)) {
        let url = formula_url(package, false);
        results.push(open_row(
            "formula-page",
            format!("Open {package} on formulae.brew.sh"),
            "Formula page",
            Some("Open"),
            url.clone(),
            format!("Open {url} in your browser."),
        ));
    }
    ExtensionOutput {
        results,
        notice: Some(if cfg!(windows) {
            "Homebrew was not found. Native Windows ansa cannot run Homebrew installed inside WSL — open brew.sh in WSL or install a native brew executable on PATH.".to_owned()
        } else {
            "Homebrew was not found on PATH or in /opt/homebrew, /usr/local or /home/linuxbrew. Install it from brew.sh, then reload extensions.".to_owned()
        }),
    }
}

fn package_list(tokens: &[&str]) -> Result<Vec<String>, String> {
    if tokens.is_empty() {
        return Err("Name a formula, for example wget or python@3.12.".to_owned());
    }
    if tokens.len() > 8 {
        return Err("List at most eight formulas at a time.".to_owned());
    }
    if let Some(bad) = tokens.iter().find(|token| !valid_package(token)) {
        return Err(format!(
            "“{}” is not a formula name. Use names such as wget or python@3.12 (flags are not accepted here).",
            truncate_chars(bad, 32)
        ));
    }
    Ok(tokens.iter().map(|token| (*token).to_owned()).collect())
}

fn package_or_error(tokens: &[&str]) -> Result<String, String> {
    match tokens {
        [package] if valid_package(package) => Ok((*package).to_owned()),
        [] => Err("Name a formula, for example wget.".to_owned()),
        [bad, ..] => Err(format!(
            "“{}” is not a single formula name. Use names such as wget or python@3.12.",
            truncate_chars(bad, 32)
        )),
    }
}

fn hub_rows(brew: &Path) -> Vec<ExtensionResult> {
    let mut rows = vec![
        command_row(
            "installed-formulae",
            "Installed Formulae",
            "List installed formulae with versions",
            "formula",
            Some("Packages"),
            brew,
            &["list", "--versions"],
            RunOutcome::Installed,
            "Runs brew list --versions and turns each line into a package row. Enter opens info; Ctrl K upgrades or uninstalls.",
        ),
        command_row(
            "installed-casks",
            "Installed Casks",
            "List installed casks with versions",
            "cask",
            Some("Packages"),
            brew,
            &["list", "--cask", "--versions"],
            RunOutcome::InstalledCasks,
            "Runs brew list --cask --versions and turns each line into a cask row. Enter opens info; Ctrl K upgrades or uninstalls.",
        ),
        command_row(
            "upgrades",
            "Review Upgrades",
            "Load outdated packages and choose what to upgrade",
            "upgrade",
            Some("Packages"),
            brew,
            &["outdated"],
            RunOutcome::Outdated,
            "Runs brew outdated and turns each line into a row. Enter on a package runs brew upgrade <name>.",
        ),
    ];
    rows.push(command_row(
        "update",
        "Update Homebrew",
        "Fetch the newest definitions from GitHub",
        "run",
        Some("Maintenance"),
        brew,
        &["update"],
        RunOutcome::ShowOutput,
        "Runs brew update directly. Output streams into the console; no shell is involved.",
    ));
    rows.push(command_row(
        "upgrade-all",
        "Upgrade All Packages",
        "Run brew upgrade for everything outdated",
        "run",
        Some("Maintenance"),
        brew,
        &["upgrade"],
        RunOutcome::ShowOutput,
        "Runs brew upgrade directly and streams its output. Use Review Upgrades to pick packages one by one.",
    ));
    rows.push(command_row(
        "doctor",
        "Run Homebrew Doctor",
        "Diagnose common Homebrew problems",
        "run",
        Some("Maintenance"),
        brew,
        &["doctor"],
        RunOutcome::ShowOutput,
        "Runs brew doctor and streams its report.",
    ));
    rows.push(command_row(
        "cleanup",
        "Clean Up",
        "Remove stale downloads and old formula versions",
        "run",
        Some("Maintenance"),
        brew,
        &["cleanup"],
        RunOutcome::ShowOutput,
        "Runs brew cleanup directly and streams its output.",
    ));
    rows.push(open_row(
        "browse",
        "Browse formulae",
        "formulae.brew.sh",
        Some("Open"),
        FORMULAE_BASE.to_owned(),
        "Open the Homebrew formula and cask browser in your browser.",
    ));
    let mut site = site_row();
    site.section = Some("Open".to_owned());
    rows.push(site);
    rows
}

fn installed_choices(brew: &Path) -> ExtensionOutput {
    ExtensionOutput {
        results: hub_rows(brew)
            .into_iter()
            .filter(|row| row.id == "installed-formulae" || row.id == "installed-casks")
            .collect(),
        notice: Some(
            "Choose formulae or casks to load installed packages. Enter on a package opens brew info; Ctrl K upgrades, uninstalls or opens its page."
                .to_owned(),
        ),
    }
}

fn upgrades_choices(brew: &Path) -> ExtensionOutput {
    let mut rows: Vec<ExtensionResult> = hub_rows(brew)
        .into_iter()
        .filter(|row| row.id == "upgrades" || row.id == "upgrade-all")
        .collect();
    for row in &mut rows {
        row.section = Some("Upgrades".to_owned());
    }
    ExtensionOutput {
        results: rows,
        notice: Some(
            "Review Upgrades loads outdated packages. Enter on a package upgrades it; Ctrl K opens info or uninstalls."
                .to_owned(),
        ),
    }
}

fn single_output_row(brew: &Path, id: &str) -> ExtensionOutput {
    let mut row = hub_rows(brew)
        .into_iter()
        .find(|row| row.id == id)
        .expect("static maintenance row");
    row.section = None;
    ExtensionOutput {
        results: vec![row],
        notice: None,
    }
}

fn parse_subcommand(
    brew: &Path,
    command: &str,
    rest: &str,
) -> Result<Vec<ExtensionResult>, String> {
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    match command {
        "install" => {
            let packages = package_list(&tokens)?;
            let args: Vec<&str> = std::iter::once("install")
                .chain(packages.iter().map(String::as_str))
                .collect();
            let first = &packages[0];
            let mut install = command_row(
                "install",
                format!("Install {}", packages.join(" ")),
                "Run brew install",
                "run",
                None,
                brew,
                &args,
                RunOutcome::ShowOutput,
                "Runs Homebrew install directly and streams its output. Press Enter to run the exact command shown.",
            );
            install.secondary_actions = vec![run_secondary(
                format!("Show Info for {first}"),
                brew,
                &["info", first.as_str()],
                RunOutcome::ShowOutput,
            )];
            let info = command_row(
                "install-info",
                format!("Show info for {first}"),
                "Run brew info before installing",
                "run",
                None,
                brew,
                &["info", first.as_str()],
                RunOutcome::ShowOutput,
                "Runs brew info for this formula.",
            );
            Ok(vec![install, info])
        }
        "uninstall" | "remove" => {
            let package = package_or_error(&tokens)?;
            Ok(vec![command_row(
                "uninstall",
                format!("Uninstall {package}"),
                "Remove this formula with Homebrew",
                "run",
                None,
                brew,
                &["uninstall", package.as_str()],
                RunOutcome::ShowOutput,
                "Runs brew uninstall directly. Homebrew removes the package and its linked files.",
            )])
        }
        "info" => {
            let package = package_or_error(&tokens)?;
            let url = formula_url(&package, false);
            let info = command_row(
                "info",
                format!("Show info for {package}"),
                "Run brew info",
                "run",
                None,
                brew,
                &["info", package.as_str()],
                RunOutcome::ShowOutput,
                "Runs brew info and streams the formula details.",
            );
            let page = open_row(
                "formula-page",
                format!("Open {package} on formulae.brew.sh"),
                "Formula page",
                None,
                url.clone(),
                format!("Open {url} in your browser."),
            );
            Ok(vec![info, page])
        }
        "search" => {
            let term = rest.trim();
            if !valid_search(term) {
                return Err("Type a search term of 80 characters or fewer.".to_owned());
            }
            Ok(vec![command_row(
                "search",
                format!("Search Homebrew for “{}”", truncate_chars(term, 48)),
                "Run brew search and turn matches into rows",
                "search",
                None,
                brew,
                &["search", term],
                RunOutcome::Search,
                "Runs brew search with this term, then turns formula and cask names into rows you can inspect, install or open.",
            )])
        }
        "upgrade" => {
            let mut args: Vec<String> = vec!["upgrade".to_owned()];
            if !tokens.is_empty() {
                args.extend(package_list(&tokens)?);
            }
            let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
            let title = if tokens.is_empty() {
                "Upgrade installed packages".to_owned()
            } else {
                format!("Upgrade {}", tokens.join(" "))
            };
            Ok(vec![command_row(
                "upgrade",
                title,
                "Run brew upgrade",
                "run",
                None,
                brew,
                &borrowed,
                RunOutcome::ShowOutput,
                "Runs brew upgrade directly and streams its output.",
            )])
        }
        "update" | "outdated" | "doctor" | "cleanup" | "list" | "autoremove" => {
            if !tokens.is_empty() {
                return Err(format!("brew {command} does not take arguments here."));
            }
            let (title, subtitle, args, outcome, detail): (
                &str,
                &str,
                Vec<&str>,
                RunOutcome,
                &str,
            ) = match command {
                "update" => (
                    "Update Homebrew",
                    "Fetch the newest definitions",
                    vec!["update"],
                    RunOutcome::ShowOutput,
                    "Runs brew update.",
                ),
                "outdated" => (
                    "Review Upgrades",
                    "Load outdated formulae and casks",
                    vec!["outdated"],
                    RunOutcome::Outdated,
                    "Runs brew outdated and turns each line into an upgrade row.",
                ),
                "doctor" => (
                    "Run Homebrew Doctor",
                    "Diagnose Homebrew problems",
                    vec!["doctor"],
                    RunOutcome::ShowOutput,
                    "Runs brew doctor.",
                ),
                "cleanup" => (
                    "Clean Up",
                    "Remove stale downloads and old versions",
                    vec!["cleanup"],
                    RunOutcome::ShowOutput,
                    "Runs brew cleanup.",
                ),
                "autoremove" => (
                    "Autoremove unused dependencies",
                    "Remove formulae installed only as dependencies",
                    vec!["autoremove"],
                    RunOutcome::ShowOutput,
                    "Runs brew autoremove.",
                ),
                _ => (
                    "Installed Formulae",
                    "List installed formulae with versions",
                    vec!["list", "--versions"],
                    RunOutcome::Installed,
                    "Runs brew list --versions and turns each line into a package row.",
                ),
            };
            Ok(vec![command_row(
                "subcommand",
                title,
                subtitle,
                "run",
                None,
                brew,
                &args,
                outcome,
                detail,
            )])
        }
        _ => Err("Unknown Homebrew command.".to_owned()),
    }
}

/// Runs the Homebrew extension for `input`.
pub fn query(input: &str, brew: Option<&Path>) -> ExtensionOutput {
    let input = input.trim();
    let Some(brew) = brew else {
        let first = input.split_whitespace().last();
        return missing_brew_output(first);
    };
    if input.is_empty() {
        return ExtensionOutput {
            results: hub_rows(brew),
            notice: Some(
                "Type a formula name to search, or try installed, upgrades, install, uninstall, info, doctor, cleanup or update."
                    .to_owned(),
            ),
        };
    }
    let lower = input.to_ascii_lowercase();
    match lower.as_str() {
        "installed" | "list" => return installed_choices(brew),
        "upgrades" | "outdated" => return upgrades_choices(brew),
        "update" => return single_output_row(brew, "update"),
        "doctor" => return single_output_row(brew, "doctor"),
        "cleanup" | "clean up" => return single_output_row(brew, "cleanup"),
        "upgrade" | "upgrade all" => return single_output_row(brew, "upgrade-all"),
        _ => {}
    }
    let mut parts = input.splitn(2, char::is_whitespace);
    let first = parts.next().unwrap_or_default();
    let rest = parts.next().unwrap_or_default().trim();
    let command = first.to_ascii_lowercase();
    if matches!(
        command.as_str(),
        "install"
            | "uninstall"
            | "remove"
            | "info"
            | "search"
            | "upgrade"
            | "update"
            | "outdated"
            | "doctor"
            | "cleanup"
            | "list"
            | "autoremove"
    ) {
        return match parse_subcommand(brew, &command, rest) {
            Ok(results) => ExtensionOutput {
                results,
                notice: None,
            },
            Err(message) => ExtensionOutput {
                results: Vec::new(),
                notice: Some(message),
            },
        };
    }

    let whole = input.trim();
    let mut results = Vec::new();
    if valid_package(whole) {
        results.push(command_row(
            "install",
            format!("Install {whole}"),
            "Run brew install",
            "run",
            None,
            brew,
            &["install", whole],
            RunOutcome::ShowOutput,
            "Runs Homebrew install directly and streams its output. Press Enter to run the exact command shown.",
        ));
        results.push(command_row(
            "info",
            format!("Show info for {whole}"),
            "Run brew info",
            "run",
            None,
            brew,
            &["info", whole],
            RunOutcome::ShowOutput,
            "Runs brew info and streams the formula details.",
        ));
        let url = formula_url(whole, false);
        results.push(open_row(
            "formula-page",
            format!("Open {whole} on formulae.brew.sh"),
            "Formula page",
            None,
            url.clone(),
            format!("Open {url} in your browser."),
        ));
    }
    if valid_search(whole) {
        results.push(command_row(
            "search",
            format!("Search Homebrew for “{}”", truncate_chars(whole, 48)),
            "Run brew search and turn matches into rows",
            "search",
            None,
            brew,
            &["search", whole],
            RunOutcome::Search,
            "Runs brew search with this term, then turns formula and cask names into rows you can inspect, install or open.",
        ));
    }
    if results.is_empty() {
        return ExtensionOutput {
            results: Vec::new(),
            notice: Some("Type a formula name or a shorter search term.".to_owned()),
        };
    }
    ExtensionOutput {
        results,
        notice: if valid_package(whole) {
            None
        } else {
            Some("Formula names contain no spaces, so only Homebrew search is shown.".to_owned())
        },
    }
}

/// Parses `brew list --versions` / `brew list --cask --versions` output.
pub fn parse_installed(lines: &[String], program: &Path, cask: bool) -> Vec<ExtensionResult> {
    let kind = if cask { "cask" } else { "formula" };
    let section = if cask { "Casks" } else { "Formulae" };
    let badge = if cask { "cask" } else { "formula" };
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with("==>")
            || line.starts_with("Warning:")
            || line.starts_with("Error:")
        {
            continue;
        }
        let mut tokens = line.split_whitespace();
        let Some(package) = tokens.next() else {
            continue;
        };
        if !valid_package(package) || !seen.insert(package.to_owned()) {
            continue;
        }
        let versions = tokens.collect::<Vec<_>>().join(" ");
        let url = formula_url(package, cask);
        let mut row = command_row(
            format!("{kind}-{}", package.to_ascii_lowercase()),
            package,
            if versions.is_empty() {
                format!("Installed Homebrew {kind}")
            } else {
                format!("{versions} · Homebrew {kind}")
            },
            badge,
            Some(section),
            program,
            &["info", package],
            RunOutcome::ShowOutput,
            format!(
                "Installed Homebrew {kind}: {package}\nVersion(s): {}\nPrimary action runs brew info <name>.\nCtrl K upgrades, uninstalls or opens its Homebrew page.",
                if versions.is_empty() {
                    "unknown"
                } else {
                    versions.as_str()
                }
            ),
        );
        row.secondary_actions = vec![
            run_secondary(
                "Upgrade",
                program,
                &["upgrade", package],
                RunOutcome::ShowOutput,
            ),
            run_secondary(
                "Uninstall",
                program,
                &["uninstall", package],
                RunOutcome::ShowOutput,
            ),
            open_secondary("Open Homebrew Page", url),
        ];
        rows.push(row);
    }
    rows
}

/// Parses `brew outdated` output into upgrade rows.
pub fn parse_outdated(lines: &[String], program: &Path) -> Vec<ExtensionResult> {
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty()
            || line.starts_with("==>")
            || line.starts_with("Warning:")
            || line.starts_with("Error:")
        {
            continue;
        }
        let mut tokens = line.splitn(2, char::is_whitespace);
        let Some(package) = tokens.next() else {
            continue;
        };
        if !valid_package(package) || !seen.insert(package.to_owned()) {
            continue;
        }
        let versions = tokens.next().unwrap_or_default().trim();
        let url = formula_url(package, false);
        let mut row = command_row(
            format!("upgrade-{}", package.to_ascii_lowercase()),
            package,
            if versions.is_empty() {
                "Outdated Homebrew package".to_owned()
            } else {
                truncate_chars(versions, 120)
            },
            "upgrade",
            Some("Upgrades"),
            program,
            &["upgrade", package],
            RunOutcome::ShowOutput,
            format!(
                "Outdated Homebrew package: {package}\n{}\nPrimary action runs brew upgrade <name>.\nCtrl K opens info, uninstalls or opens its Homebrew page.",
                if versions.is_empty() {
                    "A newer version is available."
                } else {
                    versions
                }
            ),
        );
        row.secondary_actions = vec![
            run_secondary(
                "Show Info",
                program,
                &["info", package],
                RunOutcome::ShowOutput,
            ),
            run_secondary(
                "Uninstall",
                program,
                &["uninstall", package],
                RunOutcome::ShowOutput,
            ),
            open_secondary("Open Homebrew Page", url),
        ];
        rows.push(row);
    }
    rows
}

/// Parses `brew search` output into formula and cask rows.
pub fn parse_search(lines: &[String], program: &Path) -> Vec<ExtensionResult> {
    let mut cask = false;
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(header) = line.strip_prefix("==>") {
            let lower = header.to_ascii_lowercase();
            if lower.contains("cask") {
                cask = true;
            } else if lower.contains("formula") {
                cask = false;
            }
            continue;
        }
        if line.starts_with("Warning:")
            || line.starts_with("Error:")
            || line.starts_with("If you meant")
        {
            continue;
        }
        let Some(package) = line.split_whitespace().next() else {
            continue;
        };
        if !valid_package(package) || !seen.insert((cask, package.to_owned())) {
            continue;
        }
        let kind = if cask { "cask" } else { "formula" };
        let section = if cask { "Casks" } else { "Formulae" };
        let url = formula_url(package, cask);
        let install_args: Vec<&str> = if cask {
            vec!["install", "--cask", package]
        } else {
            vec!["install", package]
        };
        let mut row = command_row(
            format!("{kind}-{}", package.to_ascii_lowercase()),
            package,
            format!("Homebrew {kind} · Enter for info"),
            kind,
            Some(section),
            program,
            &["info", package],
            RunOutcome::ShowOutput,
            format!(
                "Homebrew {kind}: {package}\nPrimary action runs brew info <name>.\nCtrl K installs it or opens its Homebrew page."
            ),
        );
        row.secondary_actions = vec![
            run_secondary(
                format!("Install {package}"),
                program,
                &install_args,
                RunOutcome::ShowOutput,
            ),
            open_secondary("Open Homebrew Page", url),
        ];
        rows.push(row);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_brew() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from("C:\\Homebrew\\bin\\brew.exe")
        } else {
            PathBuf::from("/opt/homebrew/bin/brew")
        }
    }

    fn run_action_parts(action: &ExtensionAction) -> (&Path, &[String], RunOutcome) {
        match action {
            ExtensionAction::Run {
                program,
                args,
                outcome,
                ..
            } => (program.as_path(), args, *outcome),
            other => panic!("expected run action, got {other:?}"),
        }
    }

    #[test]
    fn missing_brew_degrades_to_install_help() {
        let output = query("wget", None);
        assert!(output.notice.unwrap().contains("Homebrew was not found"));
        assert!(matches!(
            &output.results[0].action,
            ExtensionAction::OpenUrl { url } if url == BREW_SITE
        ));
        let output = query("", None);
        assert_eq!(output.results.len(), 1);
    }

    #[test]
    fn empty_query_is_a_command_hub_with_sections() {
        let brew = fake_brew();
        let output = query("", Some(&brew));
        assert!(output.results.len() >= 8);
        let (_, args, outcome) = run_action_parts(&output.results[0].action);
        assert_eq!(args, ["list", "--versions"]);
        assert_eq!(outcome, RunOutcome::Installed);
        assert_eq!(output.results[0].section.as_deref(), Some("Packages"));
        let upgrades = output
            .results
            .iter()
            .find(|row| row.id == "upgrades")
            .unwrap();
        assert_eq!(run_action_parts(&upgrades.action).2, RunOutcome::Outdated);
        assert!(output.results.iter().any(|row| row.id == "doctor"));
        assert!(output.results.iter().any(|row| row.id == "browse"));
    }

    #[test]
    fn installed_and_upgrades_commands_select_loaders() {
        let brew = fake_brew();
        let installed = query("installed", Some(&brew));
        assert_eq!(installed.results.len(), 2);
        assert_eq!(
            run_action_parts(&installed.results[0].action).2,
            RunOutcome::Installed
        );
        assert_eq!(
            run_action_parts(&installed.results[1].action).2,
            RunOutcome::InstalledCasks
        );
        let upgrades = query("upgrades", Some(&brew));
        assert_eq!(
            run_action_parts(&upgrades.results[0].action).2,
            RunOutcome::Outdated
        );
        let doctor = query("doctor", Some(&brew));
        assert_eq!(doctor.results.len(), 1);
        assert_eq!(run_action_parts(&doctor.results[0].action).1, ["doctor"]);
    }

    #[test]
    fn bare_formula_builds_install_info_page_and_search_rows() {
        let brew = fake_brew();
        let output = query("python@3.12", Some(&brew));
        assert!(output.notice.is_none());
        assert_eq!(output.results.len(), 4);
        let (_, args, outcome) = run_action_parts(&output.results[0].action);
        assert_eq!(args, ["install", "python@3.12"]);
        assert_eq!(outcome, RunOutcome::ShowOutput);
        let (_, args, _) = run_action_parts(&output.results[1].action);
        assert_eq!(args, ["info", "python@3.12"]);
        assert_eq!(
            output.results[2].action,
            ExtensionAction::OpenUrl {
                url: "https://formulae.brew.sh/formula/python%403.12".to_owned()
            }
        );
        let (_, args, outcome) = run_action_parts(&output.results[3].action);
        assert_eq!(args, ["search", "python@3.12"]);
        assert_eq!(outcome, RunOutcome::Search);
    }

    #[test]
    fn subcommands_validate_arguments_without_a_shell() {
        let brew = fake_brew();
        let install = query("install wget curl", Some(&brew));
        let (_, args, _) = run_action_parts(&install.results[0].action);
        assert_eq!(args, ["install", "wget", "curl"]);
        assert_eq!(
            install.results[0].secondary_actions[0].label,
            "Show Info for wget"
        );

        let uninstall = query("uninstall wget", Some(&brew));
        let (_, args, _) = run_action_parts(&uninstall.results[0].action);
        assert_eq!(args, ["uninstall", "wget"]);

        let search = query("search http server", Some(&brew));
        let (_, args, outcome) = run_action_parts(&search.results[0].action);
        assert_eq!(args, ["search", "http server"]);
        assert_eq!(outcome, RunOutcome::Search);

        let upgrade = query("upgrade", Some(&brew));
        let (_, args, _) = run_action_parts(&upgrade.results[0].action);
        assert_eq!(args, ["upgrade"]);
    }

    #[test]
    fn flags_and_metacharacters_are_rejected() {
        let brew = fake_brew();
        for input in [
            "install --cask firefox",
            "install wget;rm",
            "install $(whoami)",
            "uninstall a b",
            "install",
            "update extra",
        ] {
            let output = query(input, Some(&brew));
            assert!(output.results.is_empty(), "{input}");
            assert!(output.notice.is_some(), "{input}");
        }
        let spaced = query("visual studio code", Some(&brew));
        assert_eq!(spaced.results.len(), 1);
        assert_eq!(spaced.results[0].id, "search");
        assert!(spaced.notice.is_some());
    }

    #[test]
    fn parses_installed_packages_into_manageable_rows() {
        let brew = fake_brew();
        let lines: Vec<String> = [
            "wget 1.24.5",
            "python@3.12 3.12.7_1 3.12.6",
            "Warning: something",
            "bad;name 1.0",
        ]
        .iter()
        .map(|line| (*line).to_owned())
        .collect();
        let rows = parse_installed(&lines, &brew, false);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "wget");
        assert_eq!(rows[0].subtitle, "1.24.5 · Homebrew formula");
        assert_eq!(rows[0].section.as_deref(), Some("Formulae"));
        let (_, args, outcome) = run_action_parts(&rows[0].action);
        assert_eq!(args, ["info", "wget"]);
        assert_eq!(outcome, RunOutcome::ShowOutput);
        let labels: Vec<&str> = rows[0]
            .secondary_actions
            .iter()
            .map(|action| action.label.as_str())
            .collect();
        assert_eq!(labels, ["Upgrade", "Uninstall", "Open Homebrew Page"]);
        let (_, args, _) = run_action_parts(&rows[0].secondary_actions[0].action);
        assert_eq!(args, ["upgrade", "wget"]);

        let casks = parse_installed(&["firefox 121.0".to_owned()], &brew, true);
        assert_eq!(casks[0].badge, "cask");
        assert_eq!(casks[0].section.as_deref(), Some("Casks"));
        assert_eq!(
            casks[0].secondary_actions[2].action,
            ExtensionAction::OpenUrl {
                url: "https://formulae.brew.sh/cask/firefox".to_owned()
            }
        );
    }

    #[test]
    fn parses_outdated_and_search_output() {
        let brew = fake_brew();
        let rows = parse_outdated(
            &[
                "wget (1.24.5) < 1.25.0".to_owned(),
                "firefox (120.0) < 121.0".to_owned(),
                "Warning: ignored".to_owned(),
                "wget (1.24.5) < 1.25.0".to_owned(),
            ],
            &brew,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].section.as_deref(), Some("Upgrades"));
        assert!(rows[0].subtitle.contains("1.25.0"));
        let (_, args, _) = run_action_parts(&rows[0].action);
        assert_eq!(args, ["upgrade", "wget"]);

        let searched = parse_search(
            &[
                "==> Formulae".to_owned(),
                "wget".to_owned(),
                "wgetpaste".to_owned(),
                "bad;name".to_owned(),
                "==> Casks".to_owned(),
                "wget".to_owned(),
                "firefox".to_owned(),
                "==> Formulae".to_owned(),
                "wget".to_owned(),
            ],
            &brew,
        );
        assert_eq!(searched.len(), 4);
        assert_eq!(searched[0].badge, "formula");
        assert_eq!(searched[0].section.as_deref(), Some("Formulae"));
        let (_, args, outcome) = run_action_parts(&searched[0].action);
        assert_eq!(args, ["info", "wget"]);
        assert_eq!(outcome, RunOutcome::ShowOutput);
        let cask = searched.iter().find(|row| row.badge == "cask").unwrap();
        assert_eq!(cask.section.as_deref(), Some("Casks"));
        let (_, args, _) = run_action_parts(&cask.secondary_actions[0].action);
        assert_eq!(args, ["install", "--cask", "wget"]);
        assert_eq!(
            cask.secondary_actions[1].action,
            ExtensionAction::OpenUrl {
                url: "https://formulae.brew.sh/cask/wget".to_owned()
            }
        );
    }

    #[test]
    fn discovery_reads_path_entries() {
        let dir = tempfile::tempdir().unwrap();
        let name = executable_name();
        let program = dir.path().join(name);
        std::fs::write(&program, b"#!/bin/sh\n").unwrap();
        let path = std::env::join_paths([dir.path()]).unwrap();
        assert_eq!(find_on_path(Some(path.as_os_str())), Some(program));
        assert_eq!(find_on_path(Some(OsStr::new(""))), None);
        assert_eq!(find_on_path(None), None);
    }
}
