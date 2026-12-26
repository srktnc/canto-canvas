//! Decode local video frames with an installed FFmpeg executable. Call on an IO
//! thread when realtime rendering must continue while the decoder blocks.
use crate::window::Gpu;
use std::{
    io::{self, Read},
    path::Path,
    process::{Child, Command, Stdio},
};

pub struct Video {
    child: Child,
    pixels: Vec<u8>,
    size: [u32; 2],
    finished: bool,
}
impl Video {
    /// Scale each frame to the exact viewport size. Audio is discarded.
    pub fn open(file: &Path, size: [u32; 2]) -> io::Result<Self> {
        let [w, h] = size;
        let count = u64::from(w) * u64::from(h);
        if count == 0 || count > 16_777_216 || !file.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a local file and a valid viewport",
            ));
        }
        let child = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-i",
            ])
            .arg(file.canonicalize()?)
            .args([
                "-map",
                "0:v:0",
                "-an",
                "-vf",
                &format!("scale={w}:{h}"),
                "-pix_fmt",
                "rgba",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Self {
            child,
            pixels: vec![0; count as usize * 4],
            size,
            finished: false,
        })
    }
    pub fn read_frame(&mut self) -> io::Result<Option<&[u8]>> {
        if self.finished {
            return Ok(None);
        }
        let pipe = self.child.stdout.as_mut().unwrap();
        if pipe.read(&mut self.pixels[..1])? == 0 {
            self.finished = true;
            let status = self.child.wait()?;
            if !status.success() {
                return Err(io::Error::other(format!("FFmpeg exited with {status}")));
            }
            return Ok(None);
        }
        pipe.read_exact(&mut self.pixels[1..])?;
        Ok(Some(&self.pixels))
    }
    pub fn upload_next(&mut self, gpu: &Gpu, target: &wgpu::Texture) -> Result<bool, String> {
        if [target.width(), target.height()] != self.size {
            return Err("video viewport size mismatch".into());
        }
        let Some(data) = self.read_frame().map_err(|e| e.to_string())? else {
            return Ok(false);
        };
        super::upload_rgba(gpu, target, data)?;
        Ok(true)
    }
}
impl Drop for Video {
    fn drop(&mut self) {
        if !self.finished {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
