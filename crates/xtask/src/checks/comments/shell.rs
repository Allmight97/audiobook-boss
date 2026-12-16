use std::collections::VecDeque;

use super::scan::{span, Span};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Double,
    Single,
    Command,
    Arithmetic,
    Backtick,
    Parameter,
}

struct Context {
    kind: Kind,
    depth: usize,
}

#[derive(Default)]
pub struct ShellLexer {
    stack: Vec<Context>,
    queued: Vec<String>,
    bodies: VecDeque<String>,
}

fn heredoc(rest: &[u8]) -> Option<(String, usize)> {
    let mut at = 2;
    if rest.get(at) == Some(&b'-') {
        at += 1;
    }
    while matches!(rest.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }
    let quote = rest.get(at).copied().filter(|b| *b == b'\'' || *b == b'"');
    if quote.is_some() {
        at += 1;
    }
    let start = at;
    while rest
        .get(at)
        .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    {
        at += 1;
    }
    if at == start {
        return None;
    }
    let word = String::from_utf8_lossy(&rest[start..at]).into_owned();
    match quote {
        Some(q) if rest.get(at) == Some(&q) => Some((word, at + 1)),
        Some(_) => None,
        None => Some((word, at)),
    }
}

impl ShellLexer {
    pub fn line(&mut self, source: &str, line: &str, offset: usize, spans: &mut Vec<Span>) {
        if let Some(body) = self.bodies.front() {
            if line.trim() == body {
                self.bodies.pop_front();
            }
            return;
        }
        let bytes = line.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            index = self.step(bytes, index, |at| {
                spans.push(span(source, offset + at, offset + bytes.len(), false));
            });
        }
        self.bodies.extend(self.queued.drain(..));
    }

    fn push(&mut self, kind: Kind, index: usize, width: usize) -> usize {
        self.stack.push(Context { kind, depth: 0 });
        index + width
    }

    fn pop(&mut self, index: usize, width: usize) -> usize {
        self.stack.pop();
        index + width
    }

    fn step(&mut self, line: &[u8], index: usize, comment: impl FnOnce(usize)) -> usize {
        let Some(kind) = self.stack.last().map(|c| c.kind) else {
            return self.code(line, index, comment);
        };
        match kind {
            Kind::Command => self.code(line, index, comment),
            Kind::Single if line[index] == b'\'' => self.pop(index, 1),
            Kind::Single => index + 1,
            Kind::Arithmetic => self.arithmetic(line, index),
            Kind::Backtick | Kind::Parameter | Kind::Double => self.quoted(kind, line, index),
        }
    }

    fn quoted(&mut self, kind: Kind, line: &[u8], index: usize) -> usize {
        let byte = line[index];
        if byte == b'\\' {
            return index + 2;
        }
        let closer = match kind {
            Kind::Backtick => b'`',
            Kind::Parameter => b'}',
            Kind::Double | Kind::Single | Kind::Command | Kind::Arithmetic => b'"',
        };
        if byte == closer {
            return self.pop(index, 1);
        }
        if kind == Kind::Backtick {
            return index + 1;
        }
        self.expansion(line, index).unwrap_or(index + 1)
    }

    fn arithmetic(&mut self, line: &[u8], index: usize) -> usize {
        let Some(top) = self.stack.last_mut() else {
            return index + 1;
        };
        match line[index] {
            b'(' => top.depth += 1,
            b')' if top.depth > 0 => top.depth -= 1,
            b')' if line.get(index + 1) == Some(&b')') => return self.pop(index, 2),
            _ => {}
        }
        index + 1
    }

    fn expansion(&mut self, line: &[u8], index: usize) -> Option<usize> {
        let rest = &line[index..];
        if rest.starts_with(b"$((") {
            Some(self.push(Kind::Arithmetic, index, 3))
        } else if rest.starts_with(b"$(") {
            Some(self.push(Kind::Command, index, 2))
        } else if rest.starts_with(b"${") {
            Some(self.push(Kind::Parameter, index, 2))
        } else if rest.starts_with(b"`") {
            Some(self.push(Kind::Backtick, index, 1))
        } else {
            None
        }
    }

    fn code(&mut self, line: &[u8], index: usize, comment: impl FnOnce(usize)) -> usize {
        let byte = line[index];
        match byte {
            b'\\' => return index + 2,
            b'#' if index == 0 || line[index - 1].is_ascii_whitespace() => {
                comment(index);
                return line.len();
            }
            b'\'' => return self.push(Kind::Single, index, 1),
            b'"' => return self.push(Kind::Double, index, 1),
            _ if line[index..].starts_with(b"((") => return self.push(Kind::Arithmetic, index, 2),
            _ => {}
        }
        if let Some(next) = self.expansion(line, index) {
            return next;
        }
        if let Some(top) = self.stack.last_mut() {
            if byte == b'(' {
                top.depth += 1;
            } else if byte == b')' && top.depth == 0 {
                return self.pop(index, 1);
            } else if byte == b')' {
                top.depth -= 1;
            }
        }
        let rest = &line[index..];
        if rest.starts_with(b"<<<") {
            return index + 3;
        }
        if rest.starts_with(b"<<") {
            if let Some((word, width)) = heredoc(rest) {
                self.queued.push(word);
                return index + width;
            }
        }
        index + 1
    }
}
