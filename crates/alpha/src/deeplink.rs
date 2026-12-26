//! Stable command links. A link is only a catalog lookup key; the launcher
//! resolves it against the current profile and asks before dispatching it.

use ansa_domain::{BuiltinCommand, Command, CommandId, CommandKind};
use ansa_quicklinks::{encode_component, is_unreserved, is_web_scheme, scheme_of};
use percent_encoding::percent_decode_str;

pub const SCHEME: &str = "ansa";
const COMMAND_ROUTE: &str = "ansa://command/?id=";
const MAX_URL_BYTES: usize = 4096;

/// Recognizes a potential deeplink argument, including malformed ansa URLs,
/// so that callers can reject it rather than treating it as a normal launch.
pub fn is_deeplink_arg(arg: &str) -> bool {
    arg.split_once(':')
        .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case(SCHEME))
}

/// Parse a command link without interpreting the ID as a path, URL or query.
pub fn parse(url: &str) -> Result<CommandId, &'static str> {
    const INVALID: &str = "Invalid ansa deeplink. Expected ansa://command/?id=<command-id>.";
    if url.len() > MAX_URL_BYTES {
        return Err(INVALID);
    }
    let (scheme, route) = url.split_once("://").ok_or(INVALID)?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return Err(INVALID);
    }
    let (authority, query) = route.split_once('?').ok_or(INVALID)?;
    if !authority
        .strip_suffix('/')
        .unwrap_or(authority)
        .eq_ignore_ascii_case("command")
    {
        return Err(INVALID);
    }
    let encoded = query.strip_prefix("id=").ok_or(INVALID)?;
    // The only query field is `id`. Require escaped delimiters and reject
    // incomplete escapes before decoding exactly once.
    let mut parts = encoded.as_bytes().split(|byte| *byte == b'%');
    let plain_byte = |&byte: &u8| is_unreserved(byte) || byte == b':';
    if !parts.next().is_some_and(|part| part.iter().all(plain_byte))
        || !parts.all(|part| {
            part.len() >= 2
                && part[..2].iter().all(u8::is_ascii_hexdigit)
                && part[2..].iter().all(plain_byte)
        })
    {
        return Err(INVALID);
    }
    let decoded = percent_decode_str(encoded)
        .decode_utf8()
        .map_err(|_| INVALID)?;
    CommandId::new(decoded.into_owned()).map_err(|_| INVALID)
}

/// Only stable catalog commands with a supported root action may be linked.
/// Check this when showing Copy Deeplink and again immediately before running.
pub fn is_linkable(command: &Command) -> bool {
    target_id(command).is_some()
}

/// Return the portable ID encoded in a link. Rune's fallback catalog also
/// supplies the macOS/Linux desktop catalog and retains older IDs for these
/// built-ins so existing favorites and usage history keep working.
pub fn target_id(command: &Command) -> Option<CommandId> {
    let linkable = match &command.kind {
        CommandKind::Builtin(builtin) => {
            let canonical = CommandId::builtin(*builtin);
            let legacy = matches!(
                (builtin, command.id.as_str()),
                (BuiltinCommand::About, "ansa:about")
                    | (BuiltinCommand::Settings, "ansa:settings")
                    | (BuiltinCommand::RefreshApplications, "ansa:refresh")
            );
            return (legacy || command.id == canonical).then_some(canonical);
        }
        CommandKind::Application { .. } => command.id.namespace() == "app",
        CommandKind::Quicklink { url } => {
            command.id.namespace() == "quicklink"
                && scheme_of(url).is_some_and(|scheme| is_web_scheme(&scheme))
        }
        CommandKind::Feature { namespace } => {
            command.id.namespace() == namespace
                && (namespace == "extension"
                    || matches!(
                        command.id.as_str(),
                        crate::CLIPBOARD_MANAGE_COMMAND_ID
                            | crate::SNIPPET_MANAGE_COMMAND_ID
                            | crate::SCRIPT_MANAGE_COMMAND_ID
                            | crate::WINDOW_CATALOG_COMMAND_ID
                    ))
        }
    };
    linkable.then(|| command.id.clone())
}

/// Create a shareable URL from the stable ID, independent of aliases and titles.
pub fn command_url(command: &Command) -> Option<String> {
    let target = target_id(command)?;
    let url = format!("{COMMAND_ROUTE}{}", encode_component(target.as_str()));
    (url.len() <= MAX_URL_BYTES).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ansa_domain::BuiltinCommand;

    #[test]
    fn stable_ids_round_trip_without_reinterpreting_encoded_data() {
        let id = CommandId::new("app:éditeur/one%20&x=more#v").unwrap();
        let command = Command::new(
            id.clone(),
            "Editor",
            CommandKind::Application {
                path: "editor".into(),
            },
        );
        let url = command_url(&command).unwrap();
        assert_eq!(parse(&url), Ok(id));
        assert_eq!(url, command_url(&command.with_alias("edit")).unwrap());
        assert_eq!(
            command_url(&BuiltinCommand::About.command()).as_deref(),
            Some("ansa://command/?id=builtin%3Aabout")
        );
        assert_eq!(
            parse("ANSA://COMMAND?id=builtin:about"),
            Ok(CommandId::builtin(BuiltinCommand::About))
        );
    }

    #[test]
    fn legacy_rune_builtins_share_their_canonical_links() {
        for (id, builtin) in [
            ("ansa:about", BuiltinCommand::About),
            ("ansa:settings", BuiltinCommand::Settings),
            ("ansa:refresh", BuiltinCommand::RefreshApplications),
        ] {
            let legacy = Command::new(
                CommandId::new(id).unwrap(),
                builtin.title(),
                CommandKind::Builtin(builtin),
            );
            assert_eq!(command_url(&legacy), command_url(&builtin.command()));
        }
        let setup = Command::new(
            CommandId::new("ansa:setup").unwrap(),
            "Start Setup",
            CommandKind::Builtin(BuiltinCommand::Settings),
        );
        assert!(!is_linkable(&setup));
    }

    #[test]
    fn rejects_other_routes_malformed_ids_and_unsupported_parameters() {
        for url in [
            "https://command/?id=builtin%3Aabout",
            "ansa:command/?id=builtin%3Aabout",
            "ansa:nested://command/?id=builtin%3Aabout",
            "ansa://command.example/?id=builtin%3Aabout",
            "ansa://command@other/?id=builtin%3Aabout",
            "ansa://command:80/?id=builtin%3Aabout",
            "ansa://command//?id=builtin%3Aabout",
            "ansa://command/path?id=builtin%3Aabout",
            "ansa://command/?id=builtin%3Aabout#fragment",
            "ansa://command/?id=builtin%3Aabout&id=builtin%3Asettings",
            "ansa://command/?id=builtin%3Aabout&launchType=background",
            "ansa://command/?id=builtin%3A%",
            "ansa://command/?id=builtin%3A%FF",
            "ansa://command/?id=builtin%3A%00",
            "ansa://command/?id=builtin%3Aabout%0A",
            "ansa://command/?id=builtin%3AAbout+Ansa",
            "ansa://command/?id=builtin%253Aabout",
            "ansa://command/?id=about",
            "ansa://command/?id=",
        ] {
            assert!(parse(url).is_err(), "{url}");
        }
        let oversized = format!("{COMMAND_ROUTE}app%3A{}", "a".repeat(MAX_URL_BYTES));
        assert!(parse(&oversized).is_err());
    }

    #[test]
    fn only_catalog_navigation_and_supported_actions_can_be_linked() {
        let feature = |namespace: &str, local: &str| {
            Command::new(
                CommandId::from_parts(namespace, local).unwrap(),
                "Feature",
                CommandKind::Feature {
                    namespace: namespace.into(),
                },
            )
        };
        assert!(command_url(&feature("extension", "color-picker")).is_some());
        assert!(command_url(&feature("clipboard", "manage")).is_some());
        assert!(command_url(&feature("script", "manage")).is_some());
        assert!(command_url(&feature("script", "build")).is_none());
        assert!(command_url(&feature("snippet", "paste")).is_none());
        assert!(command_url(&feature("window", "left-half")).is_none());

        let quicklink = |url: &str| {
            Command::new(
                CommandId::new("quicklink:test").unwrap(),
                "Quicklink",
                CommandKind::Quicklink { url: url.into() },
            )
        };
        assert!(command_url(&quicklink("https://example.com")).is_some());
        assert!(command_url(&quicklink("file:///C:/example.txt")).is_none());
    }
}
