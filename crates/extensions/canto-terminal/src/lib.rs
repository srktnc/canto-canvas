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
