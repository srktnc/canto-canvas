//! An opt-in PTY for local desktop hosts. No shell is spawned on import.
//! Launch only trusted programs chosen by the user. Never feed UI source to it.
#![cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    num::NonZeroU16,
    sync::mpsc::{Receiver, sync_channel},
};

pub struct Terminal {
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
    writer: Box<dyn Write + Send>,
    output: Receiver<Vec<u8>>,
    vt: vt100::Parser,
}
fn size(rows: u16, cols: u16) -> Result<PtySize, String> {
    if rows == 0 || cols == 0 || u32::from(rows) * u32::from(cols) > 1_000_000 {
        return Err("invalid terminal size".into());
    }
    Ok(PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    })
}
impl Terminal {
    pub fn start(
        program: &std::path::Path,
        args: &[&str],
        rows: u16,
        cols: u16,
    ) -> Result<Self, String> {
        let spec = size(rows, cols)?;
        let pair = native_pty_system()
            .openpty(spec)
            .map_err(|e| e.to_string())?;
        let mut cmd = CommandBuilder::new(program);
        cmd.args(args.iter().copied());
        cmd.env("TERM", "xterm-256color");
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let (tx, output) = sync_channel(16);
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            master: pair.master,
            child,
            writer,
            output,
            vt: vt100::Parser::new(rows.try_into().unwrap(), cols.try_into().unwrap(), 5000),
        })
    }
    pub fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        self.writer.write_all(data)?;
        self.writer.flush()
    }
    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<(), String> {
        self.master
            .resize(size(rows, cols)?)
            .map_err(|e| e.to_string())?;
        self.vt.set_size(
            NonZeroU16::new(rows).unwrap(),
            NonZeroU16::new(cols).unwrap(),
        );
        Ok(())
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        for bytes in self.output.try_iter().take(16) {
            self.vt.process(&bytes);
            changed = true;
        }
        changed
    }
    pub fn scroll_to(&mut self, back: usize) {
        self.vt.screen_mut().set_scrollback(back)
    }
    pub fn screen(&self) -> &vt100::Screen {
        self.vt.screen()
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) && self.child.kill().is_ok() {
            let _ = self.child.wait();
        }
    }
}
#[cfg(unix)]
#[test]
fn read_ansi_on_a_real_pty() {
    let mut t = Terminal::start(
        std::path::Path::new("/usr/bin/printf"),
        &["\\033[32mready\\033[0m"],
        5,
        32,
    )
    .unwrap();
    t.resize(6, 40).unwrap();
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < 3 {
        if t.poll() && t.screen().contents().contains("ready") {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10))
    }
    panic!("missing terminal output")
}

pub use vt100::{Color as TerminalColor, Screen};
/// Half-open cell endpoints (row, column) at a particular scrollback offset.
/// Valid until output, scrollback eviction or a resize changes the content.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TerminalSelection {
    pub offset: usize,
    pub start: (u16, u16),
    pub end: (u16, u16),
}
impl TerminalSelection {
    pub fn text(&self, screen: &Screen) -> Option<String> {
        let (h, w) = screen.size();
        if self.offset != screen.scrollback()
            || [self.start, self.end]
                .iter()
                .any(|&(y, x)| y >= h.get() || x > w.get())
        {
            return None;
        }
        let ((a, b), (c, d)) = (self.start.min(self.end), self.start.max(self.end));
        Some(screen.contents_between(a, b, c, d))
    }
    pub fn contains(&self, row: u16, col: u16) -> bool {
        (self.start.min(self.end)..self.start.max(self.end)).contains(&(row, col))
    }
}
impl Terminal {
    /// Search physical rows newest first. Select a result with scroll_to(hit.offset).
    pub fn search(&mut self, needle: &str, limit: usize) -> Vec<TerminalSelection> {
        search(self.vt.screen_mut(), needle, limit)
    }
    /// A completed process can still have unread output. Continue polling to drain it.
    pub fn exit_code(&mut self) -> std::io::Result<Option<u32>> {
        self.child.try_wait().map(|s| s.map(|v| v.exit_code()))
    }
    pub fn clear_scrollback(&mut self) {
        self.vt.screen_mut().clear_scrollback();
    }
}
fn search(screen: &mut Screen, needle: &str, limit: usize) -> Vec<TerminalSelection> {
    let mut hits = Vec::new();
    if needle.is_empty() || limit == 0 {
        return hits;
    }
    let original = screen.scrollback();
    let (rows, cols) = screen.size();
    let mut offset = 0;
    let mut count = usize::from(rows.get());
    'pages: loop {
        screen.set_scrollback(offset);
        for row in (0..count as u16).rev() {
            let mut text = String::new();
            let mut map = Vec::new();
            for col in 0..cols.get() {
                let cell = screen.cell(row, col).unwrap();
                if cell.is_wide_continuation() {
                    continue;
                }
                let start = text.len();
                if cell.has_contents() {
                    text.push_str(cell.contents())
                } else {
                    text.push(' ')
                }
                map.resize(
                    text.len(),
                    (
                        col,
                        col.saturating_add(if cell.is_wide() { 2 } else { 1 })
                            .min(cols.get()),
                    ),
                );
                debug_assert!(text.len() > start);
            }
            for (pos, _) in text.rmatch_indices(needle) {
                hits.push(TerminalSelection {
                    offset,
                    start: (row, map[pos].0),
                    end: (row, map[pos + needle.len() - 1].1),
                });
                if hits.len() == limit {
                    break 'pages;
                }
            }
        }
        count = (screen.scrollback_len() - offset).min(usize::from(rows.get()));
        if count == 0 {
            break;
        }
        offset += count;
    }
    screen.set_scrollback(original);
    hits
}
#[test]
fn search_scrollback_preserves_view_and_wide_cell_bounds() {
    let mut vt = vt100::Parser::new(
        NonZeroU16::new(3).unwrap(),
        NonZeroU16::new(16).unwrap(),
        20,
    );
    vt.process("古 first\r\nsecond\r\nthird\r\nfourth\r\nfifth\r\nsixth\r\n古 last".as_bytes());
    let screen = vt.screen_mut();
    screen.set_scrollback(1);
    let hits = search(screen, "古", 4);
    assert_eq!(screen.scrollback(), 1);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].offset, 0);
    for hit in hits {
        assert_eq!(hit.end.1, 2);
        screen.set_scrollback(hit.offset);
        assert_eq!(hit.text(screen).as_deref(), Some("古"));
    }
    let first = search(screen, "first", 1)[0];
    assert_eq!(first.start.1, 3);
}
