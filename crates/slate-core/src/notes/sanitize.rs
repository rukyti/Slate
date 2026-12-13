//! Allowlist sanitiser for the sticky-note HTML subset (see docs/NOTES.md), plus the
//! plain-text projection used for search, previews and titles.
//!
//! This is deliberately not an HTML5 parser. It tokenises the input into text, start tags,
//! end tags and ignorable markup (comments, doctypes, processing instructions) and rebuilds a
//! new, well-formed document from scratch:
//!
//! * only allowlisted tags are emitted, with only allowlisted attributes, always quoted and
//!   with values from a fixed set (so no attribute value is ever copied from the input);
//! * every other tag is dropped but its text is kept; `script` and `style` are dropped with
//!   everything up to their closing tag;
//! * all text is entity-decoded and then re-escaped (`&`, `<`, `>`), so stray markup
//!   characters can never form a tag in the output;
//! * open elements are closed in order (mismatched end tags are dropped), so the output is
//!   balanced whatever the input was.
//!
//! Because the output never contains an attribute other than `data-checked="true|false"` and
//! `class="checklist"`, and never a tag outside the allowlist, it cannot carry scripts, event
//! handlers, URLs, styles or images.

/// Tags that may appear in stored note HTML.
const ALLOWED: &[&str] = &[
    "div", "p", "br", "b", "strong", "i", "em", "u", "s", "strike", "ul", "ol", "li", "span",
];
/// Tags that start a new line in the text projection.
const BLOCK: &[&str] = &["div", "p", "ul", "ol", "li"];
/// Dropped together with their content.
const RAW_DROP: &[&str] = &["script", "style"];
/// Deeper nesting is flattened (tags dropped, text kept).
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Open {
        tag: &'static str,
        attr: Option<&'static str>,
    },
    Close(&'static str),
    Br,
    Text(String),
}

/// Result of sanitising one note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sanitized {
    pub html: String,
    pub text: String,
}

/// Sanitise `input` to the allowed subset and derive its plain text.
pub fn sanitize(input: &str) -> Sanitized {
    let nodes = build(input);
    Sanitized {
        html: render_html(&nodes),
        text: render_text(&nodes),
    }
}

/// First non-empty line of `text`, trimmed and cut to `max` characters.
pub fn title_of(text: &str, max: usize) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| {
            l.chars()
                .take(max)
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .unwrap_or_default()
}

// ------------------------------------------------------------------ tokenizer

#[derive(Debug)]
enum Token<'a> {
    Text(&'a str),
    Start {
        name: String,
        attrs: Vec<(String, String)>,
    },
    End(String),
}

struct Lexer<'a> {
    s: &'a str,
    pos: usize,
}

impl<'a> Lexer<'a> {
    fn new(s: &'a str) -> Self {
        Self { s, pos: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.s[self.pos..]
    }

    fn peek_byte(&self, off: usize) -> Option<u8> {
        self.s.as_bytes().get(self.pos + off).copied()
    }

    /// Skip to just after the first occurrence of `pat` (or to the end).
    fn skip_past(&mut self, pat: &str) {
        match self.rest().find(pat) {
            Some(i) => self.pos += i + pat.len(),
            None => self.pos = self.s.len(),
        }
    }

    /// Skip a raw-text element's content up to and including `</name ...>` (ASCII case-insensitive).
    fn skip_raw(&mut self, name: &str) {
        let bytes = self.s.as_bytes();
        let mut i = self.pos;
        while i < bytes.len() {
            if bytes[i] == b'<'
                && bytes.get(i + 1) == Some(&b'/')
                && bytes.len() >= i + 2 + name.len()
                && bytes[i + 2..i + 2 + name.len()].eq_ignore_ascii_case(name.as_bytes())
                && bytes
                    .get(i + 2 + name.len())
                    .is_none_or(|c| c.is_ascii_whitespace() || *c == b'>' || *c == b'/')
            {
                self.pos = i;
                self.skip_past(">");
                return;
            }
            i += 1;
        }
        self.pos = bytes.len();
    }

    fn next_token(&mut self) -> Option<Token<'a>> {
        loop {
            if self.pos >= self.s.len() {
                return None;
            }
            let rest = self.rest();
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                self.pos += end;
                return Some(Token::Text(&rest[..end]));
            }
            match self.peek_byte(1) {
                Some(b'!') => {
                    if rest.starts_with("<!--") {
                        self.pos += 4;
                        self.skip_past("-->");
                    } else {
                        self.skip_past(">");
                    }
                    continue;
                }
                Some(b'?') => {
                    self.skip_past(">");
                    continue;
                }
                Some(b'/') if self.peek_byte(2).is_some_and(|c| c.is_ascii_alphabetic()) => {
                    self.pos += 2;
                    let name = self.read_name();
                    // Anything else inside an end tag is ignored.
                    self.skip_tag_rest()?; // unterminated tag at EOF: dropped
                    return Some(Token::End(name));
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    self.pos += 1;
                    let name = self.read_name();
                    let attrs = self.read_attrs()?; // None: unterminated, dropped
                    return Some(Token::Start { name, attrs });
                }
                _ => {
                    // A '<' that does not start markup is text.
                    self.pos += 1;
                    return Some(Token::Text("<"));
                }
            }
        }
    }

    fn read_name(&mut self) -> String {
        let rest = self.rest();
        let end = rest
            .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
            .unwrap_or(rest.len());
        self.pos += end;
        rest[..end].to_ascii_lowercase()
    }

    /// Skip to after the closing '>' of the current tag, honouring quotes. None at EOF.
    fn skip_tag_rest(&mut self) -> Option<()> {
        self.read_attrs().map(|_| ())
    }

    /// Parse attributes up to and including '>'. None when the tag is unterminated.
    fn read_attrs(&mut self) -> Option<Vec<(String, String)>> {
        let mut attrs = Vec::new();
        loop {
            let rest = self.rest();
            let skip = rest
                .find(|c: char| !(c.is_ascii_whitespace() || c == '/'))
                .unwrap_or(rest.len());
            self.pos += skip;
            match self.peek_byte(0) {
                None => return None,
                Some(b'>') => {
                    self.pos += 1;
                    return Some(attrs);
                }
                _ => {}
            }
            let rest = self.rest();
            // A leading '=' is part of the name (HTML tokenizer rule); keeps the loop progressing.
            let first = rest.chars().next().map_or(0, char::len_utf8);
            let end = rest[first..]
                .find(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>' || c == '=')
                .map_or(rest.len(), |i| i + first);
            let name = rest[..end].to_ascii_lowercase();
            self.pos += end;
            let ws = self
                .rest()
                .find(|c: char| !c.is_ascii_whitespace())
                .unwrap_or(self.rest().len());
            let mut value = String::new();
            if self.rest()[ws..].starts_with('=') {
                self.pos += ws + 1;
                let ws = self
                    .rest()
                    .find(|c: char| !c.is_ascii_whitespace())
                    .unwrap_or(self.rest().len());
                self.pos += ws;
                let rest = self.rest();
                match rest.chars().next() {
                    None => return None,
                    Some(q @ ('"' | '\'')) => {
                        let close = rest[1..].find(q)?;
                        value = decode_entities(&rest[1..1 + close]);
                        self.pos += close + 2;
                    }
                    Some(_) => {
                        let end = rest
                            .find(|c: char| c.is_ascii_whitespace() || c == '>')
                            .unwrap_or(rest.len());
                        value = decode_entities(&rest[..end]);
                        self.pos += end;
                    }
                }
            }
            attrs.push((name, value));
        }
    }
}

// ------------------------------------------------------------------ tree building

fn allowed(name: &str) -> Option<&'static str> {
    ALLOWED.iter().copied().find(|t| *t == name)
}

/// The only attribute (already serialised) an allowed tag may keep.
fn keep_attr(tag: &str, attrs: &[(String, String)]) -> Option<&'static str> {
    let value = |n: &str| attrs.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    match tag {
        "li" => match value("data-checked").map(|v| v.trim().to_ascii_lowercase()) {
            Some(v) if v == "true" => Some("data-checked=\"true\""),
            Some(v) if v == "false" => Some("data-checked=\"false\""),
            _ => None,
        },
        "ul" => value("class")
            .filter(|v| v.split_ascii_whitespace().any(|c| c == "checklist"))
            .map(|_| "class=\"checklist\""),
        _ => None,
    }
}

fn push_text(nodes: &mut Vec<Node>, s: String) {
    if s.is_empty() {
        return;
    }
    if let Some(Node::Text(prev)) = nodes.last_mut() {
        prev.push_str(&s);
    } else {
        nodes.push(Node::Text(s));
    }
}

fn build(input: &str) -> Vec<Node> {
    let mut lx = Lexer::new(input);
    let mut nodes = Vec::new();
    let mut stack: Vec<&'static str> = Vec::new();
    while let Some(tok) = lx.next_token() {
        match tok {
            Token::Text(t) => push_text(&mut nodes, decode_entities(t)),
            Token::Start { name, attrs } => {
                if RAW_DROP.contains(&name.as_str()) {
                    lx.skip_raw(&name);
                    continue;
                }
                let Some(tag) = allowed(&name) else { continue };
                if tag == "br" {
                    nodes.push(Node::Br);
                    continue;
                }
                if stack.len() >= MAX_DEPTH {
                    continue;
                }
                stack.push(tag);
                nodes.push(Node::Open {
                    tag,
                    attr: keep_attr(tag, &attrs),
                });
            }
            Token::End(name) => {
                let Some(tag) = allowed(&name) else { continue };
                if let Some(at) = stack.iter().rposition(|t| *t == tag) {
                    while stack.len() > at {
                        let t = stack.pop().expect("non-empty");
                        nodes.push(Node::Close(t));
                    }
                }
            }
        }
    }
    while let Some(t) = stack.pop() {
        nodes.push(Node::Close(t));
    }
    nodes
}

// ------------------------------------------------------------------ rendering

fn render_html(nodes: &[Node]) -> String {
    let mut out = String::new();
    for n in nodes {
        match n {
            Node::Open { tag, attr } => {
                out.push('<');
                out.push_str(tag);
                if let Some(a) = attr {
                    out.push(' ');
                    out.push_str(a);
                }
                out.push('>');
            }
            Node::Close(tag) => {
                out.push_str("</");
                out.push_str(tag);
                out.push('>');
            }
            Node::Br => out.push_str("<br>"),
            Node::Text(t) => escape_into(&mut out, t),
        }
    }
    out
}

fn escape_into(out: &mut String, t: &str) {
    for c in t.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
}

fn render_text(nodes: &[Node]) -> String {
    let mut out = String::new();
    let newline = |out: &mut String| {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
    };
    for n in nodes {
        match n {
            Node::Open { tag, .. } | Node::Close(tag) if BLOCK.contains(tag) => newline(&mut out),
            Node::Open { .. } | Node::Close(_) => {}
            Node::Br => out.push('\n'),
            Node::Text(t) => {
                // Source formatting newlines are not line breaks in rendered HTML.
                for c in t.chars() {
                    out.push(match c {
                        '\u{a0}' | '\n' | '\r' | '\t' => ' ',
                        c => c,
                    });
                }
            }
        }
    }
    // Trim trailing spaces per line, keep at most one blank line in a row.
    let mut text = String::with_capacity(out.len());
    let mut blank_run = 0;
    for line in out.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blank_run += 1;
            if blank_run > 1 {
                continue;
            }
        } else {
            blank_run = 0;
        }
        text.push_str(line);
        text.push('\n');
    }
    text.trim().to_string()
}

// ------------------------------------------------------------------ entities

/// Decode the basic named entities and numeric character references. Unknown or malformed
/// references are kept literally (and re-escaped on output).
pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.replace('\0', "");
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match decode_one(rest) {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace('\0', "")
}

/// Decode the reference at the start of `s` (which starts with '&'): (char, bytes consumed).
fn decode_one(s: &str) -> Option<(char, usize)> {
    // ';' is ASCII, so its byte index is a char boundary.
    let semi = s.as_bytes()[..s.len().min(12)]
        .iter()
        .position(|b| *b == b';')?;
    let body = &s[1..semi];
    let c = match body {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        _ => {
            let num = body.strip_prefix('#')?;
            let code = match num.strip_prefix(['x', 'X']) {
                Some(hex) if !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()) => {
                    u32::from_str_radix(hex, 16).ok()?
                }
                None if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) => {
                    num.parse().ok()?
                }
                _ => return None,
            };
            match char::from_u32(code) {
                Some('\0') | None => '\u{fffd}',
                Some(c) => c,
            }
        }
    };
    Some((c, semi + 1))
}
