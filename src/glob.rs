//! Minimal glob-to-regex translation for `-g/--glob`.
//!
//! Supports the handful of glob tokens people actually type at a prompt:
//! `*` (any run of characters, including none), `?` (exactly one
//! character), and `[...]` / `[!...]` character classes. Everything else is
//! treated as a literal and regex-escaped. This is intentionally not a full
//! shell-glob implementation (no brace expansion, no `**`) - just enough to
//! make `-g '*.rs'` or `-g 'test_?.py'` work as expected.

/// Translate a glob into a regex. `anchor_start` controls whether the
/// result is anchored to the beginning of the string (`^`): true for
/// basename matching (a glob like `*.rs` should match the *whole*
/// filename), false for `-p/--full-path` matching, where a relative glob
/// like `src/*.rs` is expected to match as a *suffix* of the full path
/// (`/home/you/project/src/main.rs`) rather than requiring the path to
/// start there. The end of the string is always anchored (`$`).
pub fn glob_to_regex(glob: &str, anchor_start: bool) -> String {
    let mut out = String::with_capacity(glob.len() * 2);
    if anchor_start {
        out.push('^');
    }
    let chars: Vec<char> = glob.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            // `[^/]*`, not `.*`: a shell-style glob's `*` does not cross a
            // path separator, which matters for `-p/--full-path` matches
            // like `-g 'src/*.rs'` (shouldn't also match `src/sub/x.rs`).
            '*' => out.push_str("[^/]*"),
            '?' => out.push_str("[^/]"),
            '[' => {
                // Copy a character class through mostly as-is, translating
                // a leading `!` (glob negation) to regex's `^`.
                let start = i;
                i += 1;
                if i < chars.len() && chars[i] == '!' {
                    i += 1;
                }
                while i < chars.len() && chars[i] != ']' {
                    i += 1;
                }
                if i >= chars.len() {
                    // unterminated class - treat the '[' as a literal
                    out.push_str("\\[");
                    i = start;
                } else {
                    out.push('[');
                    let body: String = chars[start + 1..i].iter().collect();
                    if let Some(rest) = body.strip_prefix('!') {
                        out.push('^');
                        out.push_str(rest);
                    } else {
                        out.push_str(&body);
                    }
                    out.push(']');
                }
            }
            c => {
                if regex_special(c) {
                    out.push('\\');
                }
                out.push(c);
            }
        }
        i += 1;
    }
    out.push('$');
    out
}

fn regex_special(c: char) -> bool {
    matches!(
        c,
        '.' | '+' | '(' | ')' | '|' | '^' | '$' | '{' | '}' | '\\'
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::RegexBuilder;

    fn matches(glob: &str, text: &str) -> bool {
        matches_anchored(glob, text, true)
    }

    fn matches_anchored(glob: &str, text: &str, anchor_start: bool) -> bool {
        let re = RegexBuilder::new(&glob_to_regex(glob, anchor_start))
            .case_insensitive(true)
            .build()
            .unwrap();
        re.is_match(text)
    }

    #[test]
    fn full_path_mode_matches_as_suffix_not_from_string_start() {
        // -p/--full-path: a relative glob like `src/*.rs` should match
        // anywhere a path *ends* with it, not only if the path starts there.
        assert!(matches_anchored(
            "src/*.rs",
            "/home/you/project/src/main.rs",
            false
        ));
        assert!(!matches_anchored(
            "src/*.rs",
            "/home/you/project/src/sub/main.rs",
            false
        ));
    }

    #[test]
    fn star_matches_any_run() {
        assert!(matches("*.rs", "main.rs"));
        assert!(!matches("*.rs", "main.py"));
    }

    #[test]
    fn star_does_not_cross_path_separator() {
        // shell-glob semantics: `*` matches within one path segment, so a
        // full-path glob like `src/*.rs` shouldn't also match a nested file.
        assert!(matches("src/*.rs", "src/main.rs"));
        assert!(!matches("src/*.rs", "src/sub/main.rs"));
    }

    #[test]
    fn question_matches_one_char() {
        assert!(matches("test_?.py", "test_1.py"));
        assert!(!matches("test_?.py", "test_12.py"));
    }

    #[test]
    fn character_class_and_negation() {
        assert!(matches("file[0-9].txt", "file5.txt"));
        assert!(!matches("file[0-9].txt", "fileA.txt"));
        assert!(matches("file[!0-9].txt", "fileA.txt"));
        assert!(!matches("file[!0-9].txt", "file5.txt"));
    }

    #[test]
    fn literal_dots_are_escaped() {
        assert!(matches("a.b", "a.b"));
        assert!(!matches("a.b", "aXb")); // '.' must be literal, not "any char"
    }
}
