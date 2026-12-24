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
