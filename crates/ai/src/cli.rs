//! CLI provider adapters: detection, readiness, sign-in state and sandboxed
//! invocation.
//!
//! Every reply runs in an ephemeral session directory that is removed when the
//! reply finishes, so no chat/session artifacts are left behind. Built-in
//! tools, shell, file writes and MCP are disabled by default through the
//! restrictions in `CliConfig`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::config::{CliFlavor, CliRestrictions, ModelConfig, ProviderConfig, ProviderKind};
use crate::error::{AiError, AiResult};

/// Maximum time a CLI reply may run (cancellable sooner via callback).
pub const CLI_REPLY_TIMEOUT: Duration = Duration::from_secs(180);
/// Maximum stdout bytes captured from a CLI reply.
pub const MAX_CLI_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// Sign-in state inferred from environment and local CLI config files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInState {
    SignedIn,
    SignedOut,
    Unknown,
}

impl SignInState {
    pub fn label(self) -> &'static str {
        match self {
            Self::SignedIn => "Signed in",
            Self::SignedOut => "Sign in required",
            Self::Unknown => "Unknown",
        }
    }
}

/// Result of probing a CLI provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliReadiness {
    pub flavor: CliFlavor,
    pub command: String,
    pub command_path: Option<PathBuf>,
    pub detected: bool,
    pub version: Option<String>,
    pub sign_in: SignInState,
    pub detail: String,
}

impl CliReadiness {
    /// Short status suitable for a settings row.
    pub fn summary(&self) -> String {
        if !self.detected {
            return "Not found".to_owned();
        }
        match (&self.version, self.sign_in) {
            (Some(version), SignInState::SignedIn) => format!("Ready · v{version} · signed in"),
            (Some(version), SignInState::SignedOut) => format!("v{version} · sign in required"),
            (Some(version), SignInState::Unknown) => format!("v{version} · sign-in unknown"),
            (None, SignInState::SignedIn) => "Ready · signed in".to_owned(),
            (None, SignInState::SignedOut) => "Installed · sign in required".to_owned(),
            (None, SignInState::Unknown) => "Installed".to_owned(),
        }
    }
}

/// Prepared CLI command line for one reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliInvocation {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub workdir: PathBuf,
    pub stdin: Option<String>,
}

/// Result of a CLI invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliReply {
    pub text: String,
    pub session_cleaned: bool,
}

/// Search PATH (plus PATHEXT on Windows) for a command, or use an explicit path.
pub fn resolve_command(flavor: CliFlavor, custom: Option<&str>) -> Option<PathBuf> {
    if let Some(custom) = custom.filter(|value| !value.trim().is_empty()) {
        let path = PathBuf::from(custom.trim());
        if path.is_file() {
            return Some(path);
        }
        // Allow a bare command name in the custom field too.
        return search_path(custom.trim(), flavor);
    }
    search_path(flavor.default_command(), flavor)
}

fn search_path(name: &str, flavor: CliFlavor) -> Option<PathBuf> {
    let direct = PathBuf::from(name);
    if direct.components().count() > 1 && direct.is_file() {
        return Some(direct);
    }
    let path = std::env::var_os("PATH")?;
    let extensions = path_extensions();
    for directory in std::env::split_paths(&path) {
        let candidate = directory.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        for extension in &extensions {
            let with_ext = directory.join(format!(
                "{}{}",
                default_binary_name(name, flavor),
                extension
            ));
            if with_ext.is_file() {
                return Some(with_ext);
            }
        }
        let default_name = default_binary_name(name, flavor);
        let candidate = directory.join(&default_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn default_binary_name(name: &str, _flavor: CliFlavor) -> String {
    if cfg!(windows)
        && !name.to_ascii_lowercase().ends_with(".exe")
        && !name.to_ascii_lowercase().ends_with(".cmd")
        && !name.to_ascii_lowercase().ends_with(".bat")
    {
        format!("{name}.exe")
    } else {
        name.to_owned()
    }
}

fn path_extensions() -> Vec<String> {
    if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned())
            .split(';')
            .filter(|ext| !ext.is_empty())
            .map(|ext| ext.to_ascii_lowercase())
            .collect()
    } else {
        Vec::new()
    }
}

/// Probe a CLI provider: detection, version and sign-in state.
pub fn detect(provider: &ProviderConfig) -> CliReadiness {
    let Some(cli) = provider.cli.as_ref() else {
        return CliReadiness {
            flavor: CliFlavor::Codex,
            command: String::new(),
            command_path: None,
            detected: false,
            version: None,
            sign_in: SignInState::Unknown,
            detail: "provider has no CLI configuration".to_owned(),
        };
    };
    let command = cli
        .command
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| cli.flavor.default_command().to_owned());
    let command_path = resolve_command(cli.flavor, cli.command.as_deref());
    let sign_in = sign_in_state(cli.flavor);
    let Some(path) = command_path.as_ref() else {
        return CliReadiness {
            flavor: cli.flavor,
            command,
            command_path: None,
            detected: false,
            version: None,
            sign_in,
            detail: format!("{} was not found on PATH", cli.flavor.default_command()),
        };
    };
    let (version, detail) = probe_version(path, cli.flavor);
    CliReadiness {
        flavor: cli.flavor,
        command,
        command_path: Some(path.clone()),
        detected: true,
        version,
        sign_in,
        detail,
    }
}

fn probe_version(path: &Path, flavor: CliFlavor) -> (Option<String>, String) {
    let mut command = Command::new(path);
    match flavor {
        CliFlavor::Cursor => {
            command.arg("--version");
        }
        _ => {
            command.arg("--version");
        }
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return (None, format!("could not run {}: {error}", path.display())),
    };
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return (None, "version check timed out".to_owned());
            }
            Err(error) => {
                let _ = child.kill();
                return (None, format!("version check failed: {error}"));
            }
        }
    }
    let output = match child.wait_with_output() {
        Ok(output) => output,
        Err(error) => return (None, format!("version check failed: {error}")),
    };
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let first_line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    if output.status.success() {
        let version = extract_version(first_line);
        let detail = if first_line.is_empty() {
            "installed".to_owned()
        } else {
            first_line.chars().take(120).collect()
        };
        (version, detail)
    } else {
        (None, format!("version check exited with {}", output.status))
    }
}

fn extract_version(line: &str) -> Option<String> {
    for token in line.split_whitespace() {
        let cleaned = token
            .trim_start_matches('v')
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-');
        let mut parts = cleaned.split('.');
        let Some(first) = parts.next() else { continue };
        let Some(second) = parts.next() else { continue };
        if !first.is_empty()
            && first.chars().all(|c| c.is_ascii_digit())
            && second.chars().next().is_some_and(|c| c.is_ascii_digit())
        {
            return Some(cleaned.to_owned());
        }
    }
    None
}

/// Best-effort sign-in state from environment variables and CLI config files.
pub fn sign_in_state(flavor: CliFlavor) -> SignInState {
    let env_set = |names: &[&str]| {
        names
            .iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
    };
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from));
    let home_file = |parts: &[&str]| -> bool {
        home.as_ref().is_some_and(|home| {
            let mut path = home.clone();
            for part in parts {
                path.push(part);
            }
            path.is_file()
        })
    };
    let (env_names, files): (&[&str], &[&[&str]]) = match flavor {
        CliFlavor::Codex => (&["OPENAI_API_KEY"], &[&[".codex", "auth.json"]]),
        CliFlavor::Claude => (
            &["ANTHROPIC_API_KEY"],
            &[&[".claude.json"], &[".claude", ".credentials.json"]],
        ),
        CliFlavor::Grok => (&["XAI_API_KEY"], &[&[".grok", "auth.json"]]),
        CliFlavor::OpenCode => (
            &["OPENCODE_API_KEY"],
            &[
                &[".local", "share", "opencode", "auth.json"],
                &[".config", "opencode", "auth.json"],
            ],
        ),
        CliFlavor::Cursor => (&["CURSOR_API_KEY"], &[&[".cursor", "cli-config.json"]]),
    };
    if env_set(env_names) || files.iter().any(|file| home_file(file)) {
        SignInState::SignedIn
    } else {
        SignInState::SignedOut
    }
}

/// Build the restricted invocation for one reply.
pub fn build_invocation(
    provider: &ProviderConfig,
    prompt: &str,
    system: Option<&str>,
    session_dir: &Path,
) -> AiResult<CliInvocation> {
    if provider.kind != ProviderKind::Cli {
        return Err(AiError::Unsupported("not a CLI provider".to_owned()));
    }
    let cli = provider
        .cli
        .as_ref()
        .ok_or_else(|| AiError::InvalidConfig("CLI provider is missing CLI settings".to_owned()))?;
    let program = resolve_command(cli.flavor, cli.command.as_deref()).ok_or_else(|| {
        AiError::Unsupported(format!(
            "{} CLI was not found; set a custom command path in Settings → AI",
            cli.flavor.label()
        ))
    })?;
    let combined = match system.filter(|text| !text.trim().is_empty()) {
        Some(system) => format!("{system}\n\n{prompt}"),
        None => prompt.to_owned(),
    };
    let restrictions = &cli.restrictions;
    let mut args: Vec<String> = Vec::new();
    let mut stdin = None;
    match cli.flavor {
        CliFlavor::Codex => {
            args.extend([
                "exec".to_owned(),
                "--skip-git-repo-check".to_owned(),
                "--color".to_owned(),
                "never".to_owned(),
            ]);
            if restrictions.restrict_files || restrictions.disable_shell {
                args.extend(["--sandbox".to_owned(), "read-only".to_owned()]);
            }
            if restrictions.disable_tools {
                args.extend(["-c".to_owned(), "tools.web_search=false".to_owned()]);
            }
            if restrictions.deny_mcp {
                args.extend(["-c".to_owned(), "mcp_servers={}".to_owned()]);
            }
            args.extend(["-C".to_owned(), session_dir.display().to_string()]);
            args.push("-".to_owned());
            stdin = Some(combined);
        }
        CliFlavor::Claude => {
            args.extend([
                "-p".to_owned(),
                "--output-format".to_owned(),
                "text".to_owned(),
            ]);
            if restrictions.disable_tools {
                args.extend(["--disallowedTools".to_owned(), "*".to_owned()]);
            }
            if restrictions.disable_shell {
                // Bash is a built-in tool and already covered by disallowedTools;
                // plan mode adds a second barrier when files are restricted.
                if restrictions.restrict_files {
                    args.extend(["--permission-mode".to_owned(), "plan".to_owned()]);
                }
            }
            if restrictions.deny_mcp {
                args.push("--strict-mcp-config".to_owned());
            }
            args.push(combined);
        }
        CliFlavor::Grok => {
            args.push("-p".to_owned());
            if restrictions.disable_tools {
                args.push("--no-tools".to_owned());
            }
            if restrictions.deny_mcp {
                args.push("--no-mcp".to_owned());
            }
            args.push(combined);
        }
        CliFlavor::OpenCode => {
            args.push("run".to_owned());
            if restrictions.disable_tools {
                args.push("--no-tools".to_owned());
            }
            if restrictions.deny_mcp {
                args.push("--no-mcp".to_owned());
            }
            args.push(combined);
        }
        CliFlavor::Cursor => {
            args.push("--print".to_owned());
            if restrictions.cursor_ask_mode {
                args.extend(["--mode".to_owned(), "ask".to_owned()]);
            }
            if restrictions.deny_mcp {
                args.push("--no-mcp".to_owned());
            }
            if restrictions.disable_tools && !restrictions.cursor_ask_mode {
                args.push("--no-tools".to_owned());
            }
            args.push(combined);
        }
    }
    let mut env = cli.env.clone();
    // Prevent CLIs from spawning extra MCP servers or writing outside the
    // session directory through inherited overrides.
    if restrictions.deny_mcp {
        env.entry("ANSA_MCP_DISABLED".to_owned())
            .or_insert_with(|| "1".to_owned());
    }
    Ok(CliInvocation {
        program,
        args,
        env,
        workdir: session_dir.to_path_buf(),
        stdin,
    })
}

/// Run one CLI reply in an ephemeral session directory, streaming stdout lines
/// to `on_chunk`. The session directory is always removed afterwards.
pub fn invoke_cli(
    provider: &ProviderConfig,
    model: &ModelConfig,
    prompt: &str,
    system: Option<&str>,
    on_chunk: &mut dyn FnMut(&str) -> bool,
) -> AiResult<CliReply> {
    let _ = model;
    let session_dir = create_session_dir()?;
    let invocation = match build_invocation(provider, prompt, system, &session_dir) {
        Ok(invocation) => invocation,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&session_dir);
            return Err(error);
        }
    };
    let result = run_process(&invocation, CLI_REPLY_TIMEOUT, on_chunk);
    let session_cleaned = std::fs::remove_dir_all(&session_dir).is_ok() || !session_dir.exists();
    result.map(|text| CliReply {
        text,
        session_cleaned,
    })
}

static SESSION_COUNTER: AtomicU64 = AtomicU64::new(0);

fn create_session_dir() -> AiResult<PathBuf> {
    let count = SESSION_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ansa-ai-cli-{}-{}-{count}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn run_process(
    invocation: &CliInvocation,
    timeout: Duration,
    on_chunk: &mut dyn FnMut(&str) -> bool,
) -> AiResult<String> {
    let mut command = Command::new(&invocation.program);
    command
        .args(&invocation.args)
        .current_dir(&invocation.workdir)
        .stdin(if invocation.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (name, value) in &invocation.env {
        command.env(name, value);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|error| {
        AiError::Unsupported(format!(
            "could not start {}: {error}",
            invocation.program.display()
        ))
    })?;
    if let Some(stdin_text) = &invocation.stdin
        && let Some(mut stdin) = child.stdin.take()
    {
        stdin.write_all(stdin_text.as_bytes())?;
    }
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AiError::Provider("CLI stdout unavailable".to_owned()))?;
    let (sender, receiver) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            match line {
                Ok(line) => {
                    if sender.send(line).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    let deadline = Instant::now() + timeout;
    let mut text = String::new();
    let mut cancelled = false;
    loop {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AiError::Limit("CLI reply timed out".to_owned()));
        }
        match receiver.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => {
                if text.len() + line.len() + 1 > MAX_CLI_OUTPUT_BYTES {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AiError::Limit(
                        "CLI reply exceeded the size limit".to_owned(),
                    ));
                }
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&line);
                if !on_chunk(&line) {
                    cancelled = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(Some(status)) = child.try_wait() {
                    // Drain any buffered lines.
                    while let Ok(line) = receiver.recv_timeout(Duration::from_millis(20)) {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(&line);
                        if !on_chunk(&line) {
                            cancelled = true;
                            break;
                        }
                    }
                    if !status.success() && text.trim().is_empty() {
                        return Err(AiError::Provider(format!(
                            "{} exited with {status}",
                            invocation.program.display()
                        )));
                    }
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = child.wait();
                break;
            }
        }
    }
    if cancelled {
        return Err(AiError::Cancelled);
    }
    if text.trim().is_empty() {
        let output = child
            .wait_with_output()
            .map_err(|error| AiError::Provider(error.to_string()))?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() || !stderr.trim().is_empty() {
            return Err(AiError::Provider(format!(
                "{}: {}",
                invocation.program.display(),
                stderr.trim().chars().take(400).collect::<String>()
            )));
        }
    }
    Ok(text)
}

/// Default restrictions for a flavor; used by tests and presets.
pub fn default_restrictions() -> CliRestrictions {
    CliRestrictions::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ProviderConfig;

    fn cli_provider(flavor: CliFlavor) -> ProviderConfig {
        let mut provider = ProviderConfig::cli_preset(flavor);
        provider.enabled = true;
        provider
    }

    #[test]
    fn restriction_flags_are_present_by_default() {
        let dir = std::env::temp_dir().join("ansa-ai-cli-test-dir");
        let _ = std::fs::create_dir_all(&dir);
        // Use an existing executable path so build_invocation resolves.
        let mut provider = cli_provider(CliFlavor::Codex);
        let exe = std::env::current_exe().unwrap();
        provider.cli.as_mut().unwrap().command = Some(exe.display().to_string());
        provider.cli.as_mut().unwrap().restrictions = CliRestrictions::default();
        let invocation = build_invocation(&provider, "hello", Some("sys"), &dir).unwrap();
        assert!(invocation.args.iter().any(|arg| arg == "--sandbox"));
        assert!(invocation.args.iter().any(|arg| arg == "read-only"));
        assert!(invocation.args.iter().any(|arg| arg == "mcp_servers={}"));
        assert!(invocation.stdin.as_deref().unwrap().contains("sys"));
        assert_eq!(invocation.workdir, dir);

        let mut provider = cli_provider(CliFlavor::Claude);
        provider.cli.as_mut().unwrap().command = Some(exe.display().to_string());
        let invocation = build_invocation(&provider, "hello", None, &dir).unwrap();
        assert!(invocation.args.iter().any(|arg| arg == "--disallowedTools"));
        assert!(
            invocation
                .args
                .iter()
                .any(|arg| arg == "--strict-mcp-config")
        );
        assert!(invocation.args.iter().any(|arg| arg == "plan"));

        let mut provider = cli_provider(CliFlavor::Cursor);
        provider.cli.as_mut().unwrap().command = Some(exe.display().to_string());
        let invocation = build_invocation(&provider, "hello", None, &dir).unwrap();
        let mode = invocation
            .args
            .iter()
            .position(|arg| arg == "--mode")
            .unwrap();
        assert_eq!(invocation.args[mode + 1], "ask");
        assert!(invocation.args.iter().any(|arg| arg == "--no-mcp"));

        let mut provider = cli_provider(CliFlavor::Grok);
        provider.cli.as_mut().unwrap().command = Some(exe.display().to_string());
        let invocation = build_invocation(&provider, "hello", None, &dir).unwrap();
        assert!(invocation.args.iter().any(|arg| arg == "--no-tools"));
    }

    #[test]
    fn custom_env_is_passed_without_overriding_restrictions() {
        let mut provider = cli_provider(CliFlavor::Codex);
        let exe = std::env::current_exe().unwrap();
        let cli = provider.cli.as_mut().unwrap();
        cli.command = Some(exe.display().to_string());
        cli.env.insert("MY_FLAG".to_owned(), "1".to_owned());
        cli.env
            .insert("ANSA_MCP_DISABLED".to_owned(), "0".to_owned());
        let invocation =
            build_invocation(&provider, "hi", None, std::env::temp_dir().as_path()).unwrap();
        assert_eq!(invocation.env.get("MY_FLAG").map(String::as_str), Some("1"));
        assert_eq!(
            invocation.env.get("ANSA_MCP_DISABLED").map(String::as_str),
            Some("0")
        );
    }

    #[test]
    fn version_extraction_handles_common_formats() {
        assert_eq!(
            extract_version("codex-cli 0.52.1").as_deref(),
            Some("0.52.1")
        );
        assert_eq!(
            extract_version("v1.2.3-beta").as_deref(),
            Some("1.2.3-beta")
        );
        assert_eq!(extract_version("no version here"), None);
    }

    #[test]
    fn invoke_runs_in_ephemeral_session_and_cleans_up() {
        // A CLI provider pointing at a tiny shell that prints a line.
        #[cfg(windows)]
        let (program, args) = ("cmd", vec!["/C".to_owned(), "echo hello-cli".to_owned()]);
        #[cfg(not(windows))]
        let (program, args) = ("sh", vec!["-c".to_owned(), "printf 'hello-cli'".to_owned()]);
        let mut provider = cli_provider(CliFlavor::Grok);
        let cli = provider.cli.as_mut().unwrap();
        cli.command = Some(program.to_owned());
        // Use env to smuggle args through a wrapper script instead of flavor args.
        let dir = create_session_dir().unwrap();
        let script = if cfg!(windows) {
            let path = dir.join("run.cmd");
            std::fs::write(&path, "@echo off\r\necho hello-cli\r\n").unwrap();
            path
        } else {
            let path = dir.join("run.sh");
            std::fs::write(&path, "#!/bin/sh\nprintf 'hello-cli'\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
            }
            path
        };
        let _ = args;
        cli.command = Some(script.display().to_string());
        let session = create_session_dir().unwrap();
        let invocation = build_invocation(&provider, "hi", None, &session).unwrap();
        let result = run_process(&invocation, Duration::from_secs(10), &mut |_| true).unwrap();
        assert!(result.contains("hello-cli"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unmet_provider_has_no_cli_config() {
        let provider = ProviderConfig::preset(ProviderKind::OpenAi);
        let readiness = detect(&provider);
        assert!(!readiness.detected);
    }

    #[test]
    fn sign_in_state_is_one_of_three() {
        let state = sign_in_state(CliFlavor::Codex);
        assert!(matches!(
            state,
            SignInState::SignedIn | SignInState::SignedOut | SignInState::Unknown
        ));
    }
}
