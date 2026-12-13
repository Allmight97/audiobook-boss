use std::sync::LazyLock;

use regex::Regex;

use super::scan::Span;
use super::{comment_body, decide, ends_sentence, Decision, Verdict};

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("license regex")
}

static LICENSE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)SPDX-License-Identifier:|Copyright\s+(?:\(c\)|©|\d{4})|Permission is hereby granted|licensed under the",
    )
});
static LICENSE_TERM: LazyLock<Regex> = LazyLock::new(|| regex(r"\bLicen[cs]e\b|\bSoftware\b"));
static LICENSE_PHRASE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"(?i)copyright|warrant(?:y|ies)|all rights reserved|ported from|this product includes|SPDX-License-Identifier:",
    )
});
static LINE_COMMENT: LazyLock<Regex> = LazyLock::new(|| regex(r"^\s*(?://|#)"));

pub fn is_license_block(group: &[&Span]) -> bool {
    let joined: Vec<&str> = group.iter().map(|span| span.text.as_str()).collect();
    LICENSE.is_match(&joined.join("\n"))
}

pub fn sentences(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < bytes.len() {
        if !matches!(bytes[index], b'.' | b'!' | b'?') {
            index += 1;
            continue;
        }
        let mut end = index + 1;
        while matches!(bytes.get(end), Some(b')' | b'"' | b'\'' | b'`')) {
            end += 1;
        }
        let mut next = end;
        while bytes.get(next).is_some_and(u8::is_ascii_whitespace) {
            next += 1;
        }
        if next > end {
            parts.push(&text[start..end]);
            start = next;
        }
        index = next.max(index + 1);
    }
    parts.push(&text[start..]);
    parts
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect()
}

fn licensed(text: &str) -> bool {
    sentences(text)
        .iter()
        .all(|part| LICENSE_TERM.is_match(part) || LICENSE_PHRASE.is_match(part))
}

pub fn decisions(group: &[&Span], rest: &dyn Fn(&Span) -> Verdict) -> Vec<Decision> {
    if !group.iter().all(|span| LINE_COMMENT.is_match(&span.text)) {
        return group
            .iter()
            .map(|span| decide(span, Verdict::Keep("license")))
            .collect();
    }
    let mut marked = Vec::new();
    let mut sentence: Vec<&Span> = Vec::new();
    let mut flush = |sentence: &mut Vec<&Span>| {
        let bodies: Vec<String> = sentence
            .iter()
            .map(|span| comment_body(&span.text))
            .collect();
        let keep = licensed(&bodies.join(" "));
        for span in sentence.drain(..) {
            let verdict = if keep {
                Verdict::Keep("license")
            } else {
                rest(span)
            };
            marked.push(decide(span, verdict));
        }
    };
    for span in group {
        sentence.push(span);
        if ends_sentence(span) {
            flush(&mut sentence);
        }
    }
    flush(&mut sentence);
    marked
}
