//! Markdown and LaTeX parsing for AI replies.
//!
//! Supported math forms: inline `$…$` and `\(…\)`, block `$$…$$` and `\[…\]`.

/// One rendered block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    MathBlock(String),
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    List {
        ordered: bool,
        items: Vec<Vec<Inline>>,
    },
    Quote(Vec<Inline>),
    Rule,
}

/// Inline span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Bold(String),
    Italic(String),
    Code(String),
    Link { text: String, url: String },
    Math(String),
    LineBreak,
}

/// A link found in a reply, for the link-source list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkSource {
    pub label: String,
    pub url: String,
}

/// Parse Markdown with inline and block LaTeX.
pub fn parse_markdown(source: &str) -> Vec<Block> {
    let normalized = source.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut blocks = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            index += 1;
            continue;
        }
        // Fenced code block.
        if let Some(rest) = trimmed.strip_prefix("```") {
            let language = if rest.trim().is_empty() {
                None
            } else {
                Some(rest.trim().to_owned())
            };
            let mut code = String::new();
            index += 1;
            while index < lines.len() && !lines[index].trim().starts_with("```") {
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(lines[index]);
                index += 1;
            }
            index += 1;
            blocks.push(Block::CodeBlock { language, code });
            continue;
        }
        // Block math delimiters.
        if trimmed.starts_with("$$") || trimmed.starts_with("\\[") {
            let close = if trimmed.starts_with("$$") {
                "$$"
            } else {
                "\\]"
            };
            let opener = if trimmed.starts_with("$$") {
                "$$"
            } else {
                "\\["
            };
            let mut body = trimmed[opener.len()..].to_owned();
            if let Some(position) = body.find(close) {
                body.truncate(position);
                index += 1;
                let body = body.trim().to_owned();
                if !body.is_empty() {
                    blocks.push(Block::MathBlock(body));
                }
                continue;
            }
            let mut parts = Vec::new();
            if !body.trim().is_empty() {
                parts.push(body.trim().to_owned());
            }
            index += 1;
            while index < lines.len() {
                let current = lines[index];
                if let Some(position) = current.find(close) {
                    parts.push(current[..position].trim().to_owned());
                    index += 1;
                    break;
                }
                parts.push(current.to_owned());
                index += 1;
            }
            let math = parts.join("\n").trim().to_owned();
            if !math.is_empty() {
                blocks.push(Block::MathBlock(math));
            }
            continue;
        }
        // Heading.
        if let Some(hashes) = heading_prefix(trimmed) {
            let level = hashes as u8;
            let rest = trimmed[hashes..].trim();
            blocks.push(Block::Heading {
                level,
                content: parse_inlines(rest),
            });
            index += 1;
            continue;
        }
        // Horizontal rule.
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            blocks.push(Block::Rule);
            index += 1;
            continue;
        }
        // Blockquote.
        if let Some(rest) = trimmed.strip_prefix('>') {
            let mut parts = vec![rest.trim().to_owned()];
            index += 1;
            while index < lines.len() {
                if let Some(next) = lines[index].trim().strip_prefix('>') {
                    parts.push(next.trim().to_owned());
                    index += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block::Quote(parse_inlines(&parts.join(" "))));
            continue;
        }
        // Lists (ordered and unordered).
        if let Some((ordered, first)) = list_item(trimmed) {
            let mut items = vec![parse_inlines(first)];
            index += 1;
            while index < lines.len() {
                let current = lines[index].trim();
                if let Some((next_ordered, item)) = list_item(current) {
                    if next_ordered != ordered {
                        break;
                    }
                    items.push(parse_inlines(item));
                    index += 1;
                } else if current.is_empty() {
                    break;
                } else if let Some(last) = items.last_mut() {
                    last.push(Inline::Text(" ".to_owned()));
                    last.extend(parse_inlines(current));
                    index += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block::List { ordered, items });
            continue;
        }
        // Paragraph.
        let mut paragraph = vec![trimmed.to_owned()];
        index += 1;
        while index < lines.len() {
            let current = lines[index].trim();
            if current.is_empty()
                || current.starts_with("```")
                || current.starts_with("$$")
                || current.starts_with("\\[")
                || heading_prefix(current).is_some()
                || current == "---"
                || current.starts_with('>')
                || list_item(current).is_some()
            {
                break;
            }
            paragraph.push(current.to_owned());
            index += 1;
        }
        blocks.push(Block::Paragraph(parse_inlines(&paragraph.join("\n"))));
    }
    blocks
}

fn heading_prefix(line: &str) -> Option<usize> {
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    if (1..=6).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ') {
        Some(hashes)
    } else {
        None
    }
}

fn list_item(line: &str) -> Option<(bool, &str)> {
    if let Some(rest) = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("+ "))
    {
        return Some((false, rest.trim()));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && digits <= 3 {
        let rest = &line[digits..];
        if let Some(rest) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some((true, rest.trim()));
        }
    }
    None
}

/// Parse inline Markdown/LaTeX. Math is not parsed inside code spans.
pub fn parse_inlines(text: &str) -> Vec<Inline> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut buffer = String::new();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        // Backslash escapes and \\( \\) \\[ \\] math.
        if ch == '\\' && index + 1 < chars.len() {
            match chars[index + 1] {
                '(' | '[' => {
                    let close = if chars[index + 1] == '(' { ')' } else { ']' };
                    if let Some(end) = find_math_close(&chars, index + 2, close) {
                        if !buffer.is_empty() {
                            out.push(Inline::Text(std::mem::take(&mut buffer)));
                        }
                        let math: String = chars[index + 2..end].iter().collect();
                        out.push(Inline::Math(math.trim().to_owned()));
                        index = end + 2;
                        continue;
                    }
                }
                '\\' => {
                    buffer.push('\\');
                    index += 2;
                    continue;
                }
                '*' | '_' | ']' | '#' | '`' => {
                    buffer.push(chars[index + 1]);
                    index += 2;
                    continue;
                }
                'n' => {
                    if !buffer.is_empty() {
                        out.push(Inline::Text(std::mem::take(&mut buffer)));
                    }
                    out.push(Inline::LineBreak);
                    index += 2;
                    continue;
                }
                _ => {}
            }
        }
        if ch == '\n' {
            if !buffer.is_empty() {
                out.push(Inline::Text(std::mem::take(&mut buffer)));
            }
            out.push(Inline::LineBreak);
            index += 1;
            continue;
        }
        // Inline code.
        if ch == '`'
            && let Some(end) = chars[index + 1..].iter().position(|c| *c == '`')
        {
            if !buffer.is_empty() {
                out.push(Inline::Text(std::mem::take(&mut buffer)));
            }
            let code: String = chars[index + 1..index + 1 + end].iter().collect();
            out.push(Inline::Code(code));
            index += end + 2;
            continue;
        }
        // Inline math: single dollar, non-empty, no leading/trailing space.
        if ch == '$'
            && chars.get(index + 1) != Some(&'$')
            && let Some(end) = find_dollar_close(&chars, index + 1)
        {
            let math: String = chars[index + 1..end].iter().collect();
            if !math.trim().is_empty() {
                if !buffer.is_empty() {
                    out.push(Inline::Text(std::mem::take(&mut buffer)));
                }
                out.push(Inline::Math(math.trim().to_owned()));
                index = end + 1;
                continue;
            }
        }
        // Bold (**...** or __...__).
        if (ch == '*' || ch == '_')
            && chars.get(index + 1) == Some(&ch)
            && let Some(end) = find_double(&chars, index + 2, ch)
        {
            let inner: String = chars[index + 2..end].iter().collect();
            if !inner.is_empty() {
                if !buffer.is_empty() {
                    out.push(Inline::Text(std::mem::take(&mut buffer)));
                }
                out.push(Inline::Bold(inner));
                index = end + 2;
                continue;
            }
        }
        // Italic (*...* or _..._).
        if (ch == '*' || ch == '_')
            && chars
                .get(index + 1)
                .is_some_and(|next| !next.is_whitespace())
            && let Some(end) = chars[index + 1..]
                .iter()
                .position(|next| *next == ch)
                .map(|offset| index + 1 + offset)
            && end > index + 1
        {
            let inner: String = chars[index + 1..end].iter().collect();
            let has_space = inner.contains([' ', '\n'].as_ref());
            if !has_space || inner.len() < 200 {
                if !buffer.is_empty() {
                    out.push(Inline::Text(std::mem::take(&mut buffer)));
                }
                out.push(Inline::Italic(inner));
                index = end + 1;
                continue;
            }
        }
        // Link [text](url).
        if ch == '['
            && let Some((label, url, next)) = parse_link(&chars, index)
        {
            if !buffer.is_empty() {
                out.push(Inline::Text(std::mem::take(&mut buffer)));
            }
            out.push(Inline::Link { text: label, url });
            index = next;
            continue;
        }
        // Bare URL.
        if ch == 'h' {
            let suffix: String = chars[index..].iter().collect();
            if suffix.starts_with("http://") || suffix.starts_with("https://") {
                let len = suffix
                    .find(|c: char| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"' | '\''))
                    .unwrap_or(suffix.len());
                let url: String = suffix[..len].to_owned();
                if !buffer.is_empty() {
                    out.push(Inline::Text(std::mem::take(&mut buffer)));
                }
                out.push(Inline::Link {
                    text: url.clone(),
                    url,
                });
                index += suffix[..len].chars().count();
                continue;
            }
        }
        buffer.push(ch);
        index += 1;
    }
    if !buffer.is_empty() {
        out.push(Inline::Text(buffer));
    }
    out
}

fn find_math_close(chars: &[char], start: usize, close: char) -> Option<usize> {
    let mut index = start;
    while index + 1 < chars.len() {
        if chars[index] == '\\' && chars[index + 1] == close {
            return Some(index);
        }
        if chars[index] == '\n' {
            return None;
        }
        index += 1;
    }
    None
}

fn find_dollar_close(chars: &[char], start: usize) -> Option<usize> {
    let mut index = start;
    if chars.get(index) == Some(&' ') || chars.get(index) == Some(&'\n') {
        return None;
    }
    while index < chars.len() {
        if chars[index] == '\n' {
            return None;
        }
        if chars[index] == '\\' {
            index += 2;
            continue;
        }
        if chars[index] == '$' {
            if index > start && chars[index - 1] != ' ' {
                return Some(index);
            }
            return None;
        }
        index += 1;
    }
    None
}

fn find_double(chars: &[char], start: usize, marker: char) -> Option<usize> {
    let mut index = start;
    while index + 1 < chars.len() {
        if chars[index] == marker && chars[index + 1] == marker {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn parse_link(chars: &[char], start: usize) -> Option<(String, String, usize)> {
    let mut index = start + 1;
    let mut label = String::new();
    while index < chars.len() && chars[index] != ']' {
        label.push(chars[index]);
        index += 1;
    }
    if chars.get(index) != Some(&']') || chars.get(index + 1) != Some(&'(') {
        return None;
    }
    index += 2;
    let mut url = String::new();
    while index < chars.len() && chars[index] != ')' {
        url.push(chars[index]);
        index += 1;
    }
    if chars.get(index) != Some(&')') {
        return None;
    }
    Some((label, url.trim().to_owned(), index + 1))
}

/// Collect every link in the source, deduplicated in order.
pub fn link_sources(source: &str) -> Vec<LinkSource> {
    let mut out: Vec<LinkSource> = Vec::new();
    for block in parse_markdown(source) {
        let inlines: Vec<&Inline> = match &block {
            Block::Paragraph(inlines)
            | Block::Quote(inlines)
            | Block::Heading {
                content: inlines, ..
            } => inlines.iter().collect(),
            Block::List { items, .. } => items.iter().flatten().collect(),
            _ => Vec::new(),
        };
        for inline in inlines {
            if let Inline::Link { text, url } = inline
                && !out.iter().any(|existing| existing.url == *url)
            {
                out.push(LinkSource {
                    label: text.clone(),
                    url: url.clone(),
                });
            }
        }
    }
    out
}

/// Plain-text rendering used by Markdown export and previews.
pub fn render_markdown_text(source: &str) -> String {
    let mut out = String::new();
    for block in parse_markdown(source) {
        match block {
            Block::Paragraph(inlines) => {
                out.push_str(&inline_plain(&inlines));
                out.push_str("\n\n");
            }
            Block::Heading { level, content } => {
                out.push_str(&"#".repeat(level as usize));
                out.push(' ');
                out.push_str(&inline_plain(&content));
                out.push_str("\n\n");
            }
            Block::MathBlock(math) => {
                out.push_str("$$");
                out.push_str(&math);
                out.push_str("$$\n\n");
            }
            Block::CodeBlock { language, code } => {
                out.push_str("```");
                if let Some(language) = language {
                    out.push_str(&language);
                }
                out.push('\n');
                out.push_str(&code);
                out.push_str("\n```\n\n");
            }
            Block::List { ordered, items } => {
                for (number, item) in items.iter().enumerate() {
                    if ordered {
                        out.push_str(&format!("{}. ", number + 1));
                    } else {
                        out.push_str("- ");
                    }
                    out.push_str(&inline_plain(item));
                    out.push('\n');
                }
                out.push('\n');
            }
            Block::Quote(inlines) => {
                out.push_str("> ");
                out.push_str(&inline_plain(&inlines));
                out.push_str("\n\n");
            }
            Block::Rule => out.push_str("---\n\n"),
        }
    }
    out.trim_end().to_owned()
}

fn inline_plain(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(value) => out.push_str(value),
            Inline::Bold(value) => {
                out.push_str("**");
                out.push_str(value);
                out.push_str("**");
            }
            Inline::Italic(value) => {
                out.push('*');
                out.push_str(value);
                out.push('*');
            }
            Inline::Code(value) => {
                out.push('`');
                out.push_str(value);
                out.push('`');
            }
            Inline::Link { text, url } => {
                if text == url {
                    out.push_str(url);
                } else {
                    out.push_str(&format!("[{text}]({url})"));
                }
            }
            Inline::Math(math) => {
                out.push('$');
                out.push_str(math);
                out.push('$');
            }
            Inline::LineBreak => out.push('\n'),
        }
    }
    out
}

/// Extract suggested follow-up replies appended as a fenced `suggestions` block.
pub fn split_suggestions(source: &str) -> (String, Vec<String>) {
    const MARKER: &str = "```suggestions";
    let Some(start) = source.rfind(MARKER) else {
        return (source.to_owned(), Vec::new());
    };
    let after = &source[start + MARKER.len()..];
    let Some(end) = after.find("```") else {
        return (source.to_owned(), Vec::new());
    };
    let body = after[..end].trim();
    let mut suggestions = Vec::new();
    for part in body.split(['|', '\n']) {
        let trimmed = part.trim();
        if !trimmed.is_empty() && !suggestions.iter().any(|item| item == trimmed) {
            suggestions.push(trimmed.to_owned());
        }
        if suggestions.len() >= 4 {
            break;
        }
    }
    let visible = format!("{}{}", &source[..start], &after[end + 3..])
        .trim_end()
        .to_owned();
    (visible, suggestions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_blocks_and_math_forms() {
        let source = "# Title\n\nHello **bold** and $x^2$ and \\(y+1\\)\n\n$$\nE = mc^2\n$$\n\n\\[a^2+b^2=c^2\\]\n\n```rust\nfn main() {}\n```\n\n- one\n- two\n\n> quote\n\n---";
        let blocks = parse_markdown(source);
        assert!(matches!(blocks[0], Block::Heading { level: 1, .. }));
        let Block::Paragraph(inlines) = &blocks[1] else {
            panic!("paragraph")
        };
        assert!(
            inlines
                .iter()
                .any(|i| matches!(i, Inline::Bold(t) if t == "bold"))
        );
        assert!(
            inlines
                .iter()
                .any(|i| matches!(i, Inline::Math(m) if m == "x^2"))
        );
        assert!(
            inlines
                .iter()
                .any(|i| matches!(i, Inline::Math(m) if m == "y+1"))
        );
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b, Block::MathBlock(m) if m == "E = mc^2"))
        );
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b, Block::MathBlock(m) if m == "a^2+b^2=c^2"))
        );
        assert!(
            blocks.iter().any(
                |b| matches!(b, Block::CodeBlock { language: Some(lang), .. } if lang == "rust")
            )
        );
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b, Block::List { ordered: false, items } if items.len() == 2))
        );
        assert!(blocks.iter().any(|b| matches!(b, Block::Quote(_))));
        assert!(blocks.iter().any(|b| matches!(b, Block::Rule)));
    }

    #[test]
    fn links_are_collected_and_deduplicated() {
        let source = "See [Example](https://example.com) and https://example.com and [Docs](https://docs.rs).";
        let links = link_sources(source);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].url, "https://example.com");
        assert_eq!(links[0].label, "Example");
        assert_eq!(links[1].url, "https://docs.rs");
    }

    #[test]
    fn dollar_math_requires_content_and_closing() {
        assert!(
            parse_inlines("$5 and $10")
                .iter()
                .any(|i| matches!(i, Inline::Text(_)))
        );
        assert!(
            parse_inlines("$a + b$")
                .iter()
                .any(|i| matches!(i, Inline::Math(m) if m == "a + b"))
        );
        assert!(
            parse_inlines("cost is $5")
                .iter()
                .all(|i| !matches!(i, Inline::Math(_)))
        );
    }

    #[test]
    fn suggestions_block_is_stripped() {
        let source = "Hello!\n```suggestions\nTell me more | Simplify\n```";
        let (visible, suggestions) = split_suggestions(source);
        assert_eq!(visible, "Hello!");
        assert_eq!(suggestions, vec!["Tell me more", "Simplify"]);
    }

    #[test]
    fn markdown_text_round_trips_basic_structure() {
        let text = render_markdown_text("# Hi\n\n**bold** and $x$");
        assert!(text.contains("# Hi"));
        assert!(text.contains("**bold**"));
        assert!(text.contains("$x$"));
    }
}
