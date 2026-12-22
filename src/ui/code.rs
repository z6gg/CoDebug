//! Small syntax colouring that is good enough for most languages.

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};

use super::theme::Pal;

const words: &[&str] = &[
    "abstract",
    "and",
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "crate",
    "def",
    "default",
    "defer",
    "delete",
    "do",
    "elif",
    "else",
    "end",
    "enum",
    "except",
    "export",
    "extends",
    "extern",
    "false",
    "False",
    "final",
    "finally",
    "fn",
    "for",
    "from",
    "func",
    "function",
    "go",
    "if",
    "impl",
    "implements",
    "import",
    "in",
    "interface",
    "is",
    "lambda",
    "let",
    "local",
    "loop",
    "match",
    "mod",
    "mut",
    "namespace",
    "new",
    "nil",
    "None",
    "not",
    "null",
    "or",
    "package",
    "pass",
    "private",
    "protected",
    "pub",
    "public",
    "raise",
    "ref",
    "repeat",
    "return",
    "self",
    "static",
    "struct",
    "super",
    "switch",
    "then",
    "this",
    "throw",
    "trait",
    "true",
    "True",
    "try",
    "type",
    "typeof",
    "undefined",
    "unsafe",
    "until",
    "use",
    "using",
    "var",
    "void",
    "where",
    "while",
    "with",
    "yield",
];

pub fn paint(p: &Pal, ext: &str, s: &str, font: FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let mut add = |t: &str, color: Color32| {
        job.append(t, 0.0, TextFormat { font_id: font.clone(), color, ..Default::default() });
    };
    if matches!(ext, "txt" | "md" | "log" | "csv" | "") || s.len() > 300_000 {
        add(s, p.text);
        return job;
    }
    let hash = matches!(ext, "py" | "sh" | "rb" | "toml" | "yml" | "yaml" | "ps1" | "env" | "conf");
    let dash = matches!(ext, "lua" | "luau" | "sql" | "hs");
    let b = s.as_bytes();
    let (mut i, mut from) = (0, 0);
    while i < b.len() {
        let c = b[i];
        let rest = &b[i..];
        let line = (hash && c == b'#') || (dash && rest.starts_with(b"--")) || (!hash && !dash && rest.starts_with(b"//"));
        let (end, color) = if line {
            (rest.iter().position(|c| *c == b'\n').map_or(b.len(), |n| i + n), p.faint)
        } else if !hash && !dash && rest.starts_with(b"/*") {
            (s[i + 2..].find("*/").map_or(b.len(), |n| i + n + 4), p.faint)
        } else if c == b'"' || c == b'\'' || c == b'`' {
            let mut j = i + 1;
            while j < b.len() && b[j] != c && (c == b'`' || b[j] != b'\n') {
                j += 1 + (b[j] == b'\\') as usize;
            }
            let mut j = (j + 1).min(b.len());
            while !s.is_char_boundary(j) {
                j += 1;
            }
            // rust lifetimes and apostrophes in words are not strings
            if c == b'\'' && b.get(j - 1) != Some(&c) {
                i += 1;
                continue;
            }
            (j, p.ok)
        } else if c.is_ascii_alphanumeric() || c == b'_' {
            let j = rest.iter().position(|c| !c.is_ascii_alphanumeric() && *c != b'_').map_or(b.len(), |n| i + n);
            let w = &s[i..j];
            if c.is_ascii_digit() {
                (j, p.friend)
            } else if words.contains(&w) {
                (j, p.you)
            } else {
                i = j;
                continue;
            }
        } else {
            i += 1;
            continue;
        };
        if from < i {
            add(&s[from..i], p.text);
        }
        add(&s[i..end], color);
        i = end;
        from = end;
    }
    if from < b.len() {
        add(&s[from..], p.text);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_every_character() {
        for s in ["let a = 'x'; // é", "fn a<'a>(x: &'a str) {}", "s = \"\\\"é\" /* open", "it's ok 'é", "'", "a\\"] {
            assert_eq!(paint(&super::super::theme::night, "rs", s, FontId::monospace(12.0)).text, s);
        }
    }
}
