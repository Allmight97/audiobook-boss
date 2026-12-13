use std::sync::LazyLock;

use regex::Regex;

use super::shell::ShellLexer;

#[derive(Clone, Debug)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub text: String,
    pub doc: bool,
}

pub fn span(source: &str, start: usize, end: usize, doc: bool) -> Span {
    let before = source.as_bytes().get(..start).unwrap_or_default();
    Span {
        start,
        end,
        line: before.iter().filter(|b| **b == b'\n').count() + 1,
        text: source.get(start..end).unwrap_or_default().to_owned(),
        doc,
    }
}

pub fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

fn skip_quoted(b: &[u8], index: usize, quote: u8) -> usize {
    let mut cursor = index + 1;
    while cursor < b.len() {
        if b[cursor] == b'\\' {
            cursor += 2;
            continue;
        }
        if b[cursor] == quote {
            return cursor + 1;
        }
        cursor += 1;
    }
    b.len()
}

fn skip_block(b: &[u8], index: usize) -> usize {
    let mut cursor = index + 2;
    let mut depth = 1;
    while cursor < b.len() {
        if b[cursor..].starts_with(b"/*") {
            depth += 1;
            cursor += 2;
        } else if b[cursor..].starts_with(b"*/") {
            depth -= 1;
            cursor += 2;
            if depth == 0 {
                return cursor;
            }
        } else {
            cursor += 1;
        }
    }
    b.len()
}

fn skip_tick(source: &str, index: usize) -> usize {
    let b = source.as_bytes();
    if b.get(index + 1) == Some(&b'\\') {
        let mut cursor = index + 2;
        while cursor < b.len() && b[cursor] != b'\'' {
            cursor += if b[cursor] == b'\\' { 2 } else { 1 };
        }
        return b.len().min(cursor + 1);
    }
    if let Some(next) = source.get(index + 1..).and_then(|rest| rest.chars().next()) {
        let after = index + 1 + next.len_utf8();
        if next != '\'' && b.get(after) == Some(&b'\'') {
            return after + 1;
        }
    }
    let mut cursor = index + 1;
    while cursor < b.len() && is_word(b[cursor]) {
        cursor += 1;
    }
    cursor
}

fn skip_raw(b: &[u8], index: usize) -> usize {
    let mut cursor = index;
    if matches!(b.get(cursor), Some(b'b' | b'c')) {
        cursor += 1;
    }
    if b.get(cursor) != Some(&b'r') {
        return index;
    }
    cursor += 1;
    let mut hashes = 0;
    while b.get(cursor) == Some(&b'#') {
        hashes += 1;
        cursor += 1;
    }
    if b.get(cursor) != Some(&b'"') {
        return index;
    }
    let mut closer = vec![b'"'];
    closer.extend(std::iter::repeat_n(b'#', hashes));
    b[cursor + 1..]
        .windows(closer.len())
        .position(|window| window == closer.as_slice())
        .map_or(b.len(), |at| cursor + 1 + at + closer.len())
}

fn skip_literal(source: &str, index: usize) -> Option<usize> {
    let b = source.as_bytes();
    if index == 0 || !is_word(b[index - 1]) {
        let raw = skip_raw(b, index);
        if raw != index {
            return Some(raw);
        }
        let prefixed = matches!(b[index], b'b' | b'c');
        match b.get(index + 1) {
            Some(b'"') if prefixed => return Some(skip_quoted(b, index + 1, b'"')),
            Some(b'\'') if prefixed => return Some(skip_tick(source, index + 1)),
            _ if b[index] == b'\'' => return Some(skip_tick(source, index)),
            _ => {}
        }
    }
    (b[index] == b'"').then(|| skip_quoted(b, index, b'"'))
}

pub fn extract_rust(source: &str) -> Vec<Span> {
    let b = source.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0;
    while index < b.len() {
        let rest = &b[index..];
        if rest.starts_with(b"//") {
            let end = rest
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(b.len(), |at| index + at);
            let doc = matches!(rest.get(2), Some(b'/' | b'!'));
            spans.push(span(source, index, end, doc));
            index = end;
        } else if rest.starts_with(b"/*") {
            let end = skip_block(b, index);
            let doc = matches!(rest.get(2), Some(b'*' | b'!'));
            spans.push(span(source, index, end, doc));
            index = end;
        } else if let Some(end) = skip_literal(source, index) {
            index = end;
        } else if is_word(b[index]) {
            while index < b.len() && is_word(b[index]) {
                index += 1;
            }
        } else {
            index += 1;
        }
    }
    spans
}

pub fn each_line(source: &str, mut visit: impl FnMut(&str, usize, usize)) {
    let mut offset = 0;
    for (index, line) in source.split('\n').enumerate() {
        visit(line, offset, index);
        offset += line.len() + 1;
    }
}

pub fn extract_shell(source: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut lexer = ShellLexer::default();
    each_line(source, |line, offset, _| {
        if !(offset == 0 && line.starts_with("#!")) {
            lexer.line(source, line, offset, &mut spans);
        }
    });
    spans
}

fn hash_index(line: &str, toml: bool) -> Option<usize> {
    let b = line.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = 0;
    while index < b.len() {
        let byte = b[index];
        if let Some(open) = quote {
            if byte == b'\\' && open != b'\'' {
                index += 1;
            } else if byte == open {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'#' && (toml || index == 0 || b[index - 1].is_ascii_whitespace()) {
            return Some(index);
        }
        index += 1;
    }
    None
}

static TRIPLE_QUOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""""|'''"#).expect("regex"));

pub fn extract_toml(source: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut inside = false;
    each_line(source, |line, offset, _| {
        let continued = inside;
        if TRIPLE_QUOTE.find_iter(line).count() % 2 == 1 {
            inside = !inside;
        }
        if continued {
            return;
        }
        if let Some(hash) = hash_index(line, true) {
            spans.push(span(source, offset + hash, offset + line.len(), false));
        }
    });
    spans
}

static BLOCK_SCALAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\s*)(-\s+)?(?:([\w.-]+)\s*:\s*)?[|>][-+\d]*\s*(?:#.*)?$").expect("regex")
});

#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlMode {
    Yaml,
    Literal,
    Run(usize),
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn yaml_modes(lines: &[&str]) -> Vec<YamlMode> {
    let mut modes = vec![YamlMode::Yaml; lines.len()];
    let mut index = 0;
    while index < lines.len() {
        let Some(open) = BLOCK_SCALAR.captures(lines[index]) else {
            index += 1;
            continue;
        };
        let (spaces, dash, key) = (open.get(1), open.get(2), open.get(3));
        if key.is_none() && dash.is_none() {
            index += 1;
            continue;
        }
        let width = spaces.map_or(0, |m| m.len()) + key.and(dash).map_or(0, |m| m.len());
        let mode = if key.map(|m| m.as_str()) == Some("run") {
            YamlMode::Run(index)
        } else {
            YamlMode::Literal
        };
        let mut child = index + 1;
        while child < lines.len() {
            if !lines[child].trim().is_empty() {
                if indent(lines[child]) <= width {
                    break;
                }
                modes[child] = mode;
            }
            child += 1;
        }
        index = child;
    }
    modes
}

pub fn extract_yaml(source: &str) -> Vec<Span> {
    let lines: Vec<&str> = source.split('\n').collect();
    let modes = yaml_modes(&lines);
    let mut spans = Vec::new();
    let mut lexer: Option<(usize, ShellLexer)> = None;
    each_line(source, |line, offset, index| match modes[index] {
        YamlMode::Run(owner) => {
            if lexer.as_ref().is_none_or(|(block, _)| *block != owner) {
                lexer = Some((owner, ShellLexer::default()));
            }
            if let Some((_, shell)) = lexer.as_mut() {
                shell.line(source, line, offset, &mut spans);
            }
        }
        YamlMode::Literal => {}
        YamlMode::Yaml => {
            if let Some(hash) = hash_index(line, false) {
                spans.push(span(source, offset + hash, offset + line.len(), false));
            }
        }
    });
    spans
}
