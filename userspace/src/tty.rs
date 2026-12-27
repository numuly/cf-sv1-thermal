//! Read-only terminal width query (std + C ABI FFI only).
//!
//! The menu needs the terminal column count to mirror the old narrow-terminal
//! behaviour without pulling in a terminal crate. This module performs only
//! `ioctl(TIOCGWINSZ)` on stdin; it does not change terminal modes and does not
//! use termios/raw mode. Failures and non-TTY stdin fall back to `COLUMNS` or 80.
use std::io::IsTerminal;
use std::os::raw::c_ulong;

#[repr(C)]
struct WinSize {
    ws_row: u16,
    ws_col: u16,
    ws_xpixel: u16,
    ws_ypixel: u16,
}

const TIOCGWINSZ: c_ulong = 0x5413;

unsafe extern "C" {
    fn ioctl(fd: i32, request: c_ulong, ...) -> i32;
}

/// Columns reported by `ioctl(TIOCGWINSZ)` when stdin is a terminal.
pub fn terminal_width() -> Option<usize> {
    if !std::io::stdin().is_terminal() {
        return None;
    }
    let mut ws = WinSize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: read-only TIOCGWINSZ fills the valid WinSize pointed to by &mut ws.
    let rc = unsafe { ioctl(0, TIOCGWINSZ, &mut ws as *mut WinSize) };
    if rc == 0 && ws.ws_col > 0 {
        Some(usize::from(ws.ws_col))
    } else {
        None
    }
}

/// Terminal columns with the `COLUMNS` environment fallback and default 80.
pub fn terminal_columns() -> usize {
    terminal_width()
        .or_else(|| {
            std::env::var("COLUMNS")
                .ok()
                .and_then(|value| value.trim().parse::<usize>().ok())
                .filter(|cols| *cols > 0)
        })
        .unwrap_or(crate::menu::DEFAULT_COLS)
}

/// Semantic ANSI accents, enabled only on an interactive terminal that opts in.
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const RED: &str = "\x1b[31m";
const CYAN: &str = "\x1b[36m";
const RESET: &str = "\x1b[0m";

/// True only on a real stdout TTY without `NO_COLOR` or `TERM=dumb`.
#[must_use]
pub fn color_enabled() -> bool {
    if !std::io::stdout().is_terminal() || crate::menu::term_is_dumb() {
        return false;
    }
    std::env::var("NO_COLOR")
        .map(|v| v.is_empty())
        .unwrap_or(true)
}

const TOKENS: &[(&str, &str)] = &[
    ("healthy: true", GREEN),
    ("healthy: false", RED),
    ("warning:", YELLOW),
    ("FAIL", RED),
    ("✗", RED),
    ("✓", GREEN),
    ("disabled", YELLOW),
    ("enabled", GREEN),
    ("none", GREEN),
    ("ok", GREEN),
];

fn token_color(rest: &str, prev: Option<char>) -> Option<(&'static str, &'static str)> {
    if prev.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    for &(word, color) in TOKENS {
        if let Some(after) = rest.strip_prefix(word)
            && after
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
        {
            return Some((word, color));
        }
    }
    None
}

/// Apply restrained, semantic color to already width-fitted human-readable lines.
/// Machine formats (`--json`, `--kv`) must never be passed through this function.
#[must_use]
pub fn highlight_human(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        if line.trim_start().starts_with("=== ") {
            out.push_str(CYAN);
            out.push_str(BOLD);
            out.push_str(line);
            out.push_str(RESET);
        } else if !line.trim().is_empty() && line.trim().chars().all(|c| c == '─') {
            out.push_str(DIM);
            out.push_str(line);
            out.push_str(RESET);
        } else if line.starts_with('[') && line.ends_with(']')
            || line.chars().next().is_some_and(|c| !c.is_whitespace()) && line.ends_with(':')
        {
            out.push_str(BOLD);
            out.push_str(line);
            out.push_str(RESET);
        } else if let Some(idx) = line.find('▸') {
            let (before, after) = line.split_at(idx);
            let end = after.find("  ").unwrap_or(after.len());
            out.push_str(before);
            out.push_str(CYAN);
            out.push_str(BOLD);
            out.push_str(&after[..end]);
            out.push_str(RESET);
            out.push_str(&after[end..]);
        } else if let Some(mark) = line
            .trim_start()
            .chars()
            .next()
            .filter(|c| *c == '✓' || *c == '✗')
        {
            let color = if mark == '✓' { GREEN } else { RED };
            let idx = line.find(mark).expect("mark present");
            out.push_str(&line[..idx]);
            out.push_str(color);
            out.push(mark);
            out.push_str(RESET);
            let rest = &line[idx + mark.len_utf8()..];
            if let Some((head, tail)) = rest.rsplit_once(": ") {
                out.push_str(head);
                out.push_str(": ");
                let (word, c) = if tail == "ok" {
                    ("ok", GREEN)
                } else {
                    ("FAIL", RED)
                };
                out.push_str(c);
                out.push_str(word);
                out.push_str(RESET);
            } else {
                out.push_str(rest);
            }
        } else {
            let mut pos = 0;
            let mut prev = None;
            while pos < line.len() {
                let rest = &line[pos..];
                if let Some((word, color)) = token_color(rest, prev) {
                    out.push_str(color);
                    out.push_str(word);
                    out.push_str(RESET);
                    prev = word.chars().last();
                    pos += word.len();
                } else {
                    let ch = rest.chars().next().expect("non-empty rest");
                    out.push(ch);
                    prev = Some(ch);
                    pos += ch.len_utf8();
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_is_semantic_and_leaves_plain_lines_intact() {
        let line = "=== Status\n  status: ok\n  check temps: ok\n  check epp: FAIL";
        let styled = highlight_human(line);
        assert!(styled.contains("\x1b[36m\x1b[1m=== Status\x1b[0m"));
        assert!(styled.contains("\x1b[32mok\x1b[0m"));
        assert!(styled.contains("\x1b[31mFAIL\x1b[0m"));
        let checked = highlight_human("  ✓ check postinst_hook: ok\n  ✓ check errors: ok");
        assert!(!checked.contains("postinst_ho\x1b["));
        assert!(!checked.contains("\x1b[31mcheck errors"));
        assert_eq!(
            styled
                .replace('\x1b', "")
                .replace("[0m", "")
                .replace("[1m", "")
                .replace("[2m", "")
                .replace("[31m", "")
                .replace("[32m", "")
                .replace("[33m", "")
                .replace("[36m", ""),
            line
        );
    }
}
