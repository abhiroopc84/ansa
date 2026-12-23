//! Small validation and template helpers shared by extensions.
//!
//! Extension templates are intentionally tiny: a template may contain literal
//! text and the single placeholder `{query}`. There is no expression language,
//! shell expansion, or arbitrary formatting.

/// Maximum characters kept from one extension query.
pub const MAX_QUERY_CHARS: usize = 256;

/// Percent-encodes a query for use inside a URL path or query component.
///
/// Unreserved RFC 3986 characters are kept; every other UTF-8 byte becomes
/// `%XX`. Spaces therefore become `%20`, never `+`, so the same value works
/// in paths and query strings.
pub fn percent_encode(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(char::from(*byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(output, "%{byte:02X}");
        }
    }
    output
}

/// Truncates text to at most `limit` Unicode scalar values, appending an
/// ellipsis when characters were dropped.
pub fn truncate_chars(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_owned();
    }
    let mut output: String = value.chars().take(limit.saturating_sub(1)).collect();
    output.push('…');
    output
}

/// Whether `value` is a lowercase slug suitable for an extension or command
/// identifier: ASCII lowercase letters/digits and `-`, starting with a letter
/// or digit, at most `max_len` characters.
pub fn is_slug(value: &str, max_len: usize) -> bool {
    !value.is_empty()
        && value.len() <= max_len
        && value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Whether `value` can trigger an extension from the root search field.
///
/// Triggers are lowercase ASCII tokens of 2–24 characters; they may contain
/// letters, digits and hyphens. Requiring at least two characters keeps a
/// trigger from swallowing single-letter searches.
pub fn is_trigger(value: &str) -> bool {
    (2..=24).contains(&value.len())
        && value
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Whether `value` contains no control characters and no leading/trailing
/// whitespace surprises. Newlines are rejected by callers that need one line.
pub fn is_single_line_clean(value: &str) -> bool {
    !value.chars().any(|character| character.is_control())
}

/// Checks a template for balanced, known placeholders.
///
/// Only `{query}` is supported. A literal unmatched brace is rejected so a
/// typo fails at manifest validation instead of at invocation time.
pub fn validate_template(value: &str) -> Result<(), String> {
    let mut remainder = value;
    while let Some(open) = remainder.find('{') {
        let before = &remainder[..open];
        if before.contains('}') {
            return Err("unmatched '}' in template".to_owned());
        }
        let after = &remainder[open + 1..];
        let Some(close) = after.find('}') else {
            return Err("unmatched '{' in template".to_owned());
        };
        let name = &after[..close];
        if name != "query" {
            return Err(format!(
                "unknown placeholder '{{{name}}}' (only {{query}} is supported)"
            ));
        }
        remainder = &after[close + 1..];
    }
    if remainder.contains('}') {
        return Err("unmatched '}' in template".to_owned());
    }
    Ok(())
}

/// Replaces every `{query}` placeholder with `replacement`.
pub fn expand_template(template: &str, replacement: &str) -> String {
    template.replace("{query}", replacement)
}

/// Validates an already-expanded HTTPS URL. This is deliberately strict:
/// extensions may open web links, but never local files, script schemes, or
/// URLs containing whitespace or control characters.
pub fn is_valid_https_url(url: &str) -> bool {
    if url.len() > 2048 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = url
        .get(..8)
        .filter(|prefix| prefix.eq_ignore_ascii_case("https://"))
        .map(|_| &url[8..])
    else {
        return false;
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains('\\')
        || authority.starts_with('.')
        || authority.ends_with('.')
    {
        return false;
    }
    let host_port = authority;
    let host = host_port.split(':').next().unwrap_or_default();
    !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
        && host_port.split_once(':').is_none_or(|(_, port)| {
            !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit())
        })
}

/// Checks an HTTPS URL template before `{query}` substitution by replacing
/// each placeholder with a harmless literal and running the URL check.
pub fn is_https_placeholder_template(template: &str) -> bool {
    let sample = template.replace("{query}", "query");
    is_valid_https_url(&sample)
}

/// Validates a `spotify:` URI. The host opener only receives URIs that pass
/// this check.
pub fn is_spotify_uri(uri: &str) -> bool {
    if uri.len() > 512 || uri.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = uri
        .strip_prefix("spotify:")
        .or_else(|| uri.strip_prefix("SPOTIFY:"))
    else {
        return false;
    };
    if rest.is_empty() {
        // The bare `spotify:` link asks the registered handler to open the app.
        return true;
    }
    rest.split(':').all(|segment| {
        !segment.is_empty()
            && segment.len() <= 64
            && segment.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'%' | b'.')
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_is_component_safe() {
        assert_eq!(percent_encode("Daft Punk"), "Daft%20Punk");
        assert_eq!(percent_encode("a/b?c#d&e=f"), "a%2Fb%3Fc%23d%26e%3Df");
        assert_eq!(percent_encode("café"), "caf%C3%A9");
        assert_eq!(percent_encode("keep-_.~"), "keep-_.~");
    }

    #[test]
    fn template_validation_only_accepts_query_placeholders() {
        assert!(validate_template("https://example.com/?q={query}").is_ok());
        assert!(validate_template("plain text").is_ok());
        assert!(validate_template("{query} and {query}").is_ok());
        assert!(validate_template("{query").is_err());
        assert!(validate_template("query}").is_err());
        assert!(validate_template("{name}").is_err());
        assert!(validate_template("{query}{query").is_err());
        assert_eq!(expand_template("search {query}!", "cats"), "search cats!");
    }

    #[test]
    fn https_validation_rejects_unsafe_targets() {
        assert!(is_valid_https_url("https://github.com/ansalabs/ansa"));
        assert!(is_valid_https_url("https://example.com:8443/a?b=c#d"));
        assert!(!is_valid_https_url("http://example.com"));
        assert!(!is_valid_https_url("https://"));
        assert!(!is_valid_https_url("https:///path"));
        assert!(!is_valid_https_url("https://example.com/a b"));
        assert!(!is_valid_https_url("https://user@example.com"));
        assert!(!is_valid_https_url(r"https://example.com\@evil.test"));
        assert!(!is_valid_https_url("file:///etc/passwd"));
        assert!(!is_valid_https_url("javascript:alert(1)"));
        assert!(!is_valid_https_url("https://exa mple.com"));
        assert!(!is_valid_https_url("https://example.com:abc"));
    }

    #[test]
    fn spotify_uris_are_bounded() {
        assert!(is_spotify_uri("spotify:"));
        assert!(is_spotify_uri("spotify:search:Daft%20Punk"));
        assert!(is_spotify_uri("spotify:track:4cOdK2wGLETKBW3PvgPWqT"));
        assert!(!is_spotify_uri("spotify:search:two words"));
        assert!(!is_spotify_uri("https://open.spotify.com"));
        assert!(!is_spotify_uri("spotify:search:"));
    }

    #[test]
    fn slugs_and_triggers_are_strict() {
        assert!(is_slug("color-picker", 32));
        assert!(!is_slug("Color", 32));
        assert!(!is_slug("-leading", 32));
        assert!(!is_slug("has space", 32));
        assert!(is_trigger("gh"));
        assert!(!is_trigger("g"));
        assert!(!is_trigger("Github"));
    }

    #[test]
    fn truncation_is_character_safe() {
        assert_eq!(truncate_chars("hello", 5), "hello");
        assert_eq!(truncate_chars("hello", 4), "hel…");
        assert_eq!(truncate_chars("café au lait", 5), "café…");
    }
}
