//! File-backed playback. Opening or replacing a track leaves playback paused.
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::{fs::File, path::Path, time::Duration};

pub struct Track {
    player: Player,
    _device: MixerDeviceSink,
    pub title: String,
    pub duration: Option<Duration>,
}
impl Track {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let source = Decoder::try_from(file).map_err(|e| e.to_string())?;
        let duration = source.total_duration();
        let mut device = DeviceSinkBuilder::open_default_sink().map_err(|e| e.to_string())?;
        device.log_on_drop(false);
        let player = Player::connect_new(device.mixer());
        player.pause();
        player.append(source);
        Ok(Self {
            player,
            _device: device,
            title: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            duration,
        })
    }
    pub fn elapsed(&self) -> Duration {
        self.player.get_pos()
    }
    pub fn playing(&self) -> bool {
        !self.player.is_paused() && !self.player.empty()
    }
    pub fn finished(&self) -> bool {
        self.player.empty()
    }
    pub fn toggle(&self) {
        if self.playing() {
            self.player.pause()
        } else {
            self.player.play()
        }
    }
    pub fn set_volume(&self, v: f32) {
        self.player.set_volume(v.clamp(0., 1.))
    }
    pub fn seek(&self, progress: f32) -> Result<(), String> {
        let d = self.duration.ok_or("No seekable duration")?;
        if !progress.is_finite() {
            return Err("Invalid seek position".into());
        }
        self.player
            .try_seek(d.mul_f32(progress.clamp(0., 1.)))
            .map_err(|e| e.to_string())
    }
}
#[test]
fn decode_known_silent_pcm_without_audio_output() {
    let mut data=b"RIFF\x64\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\x40\x00\x00\x00".to_vec();
    data.extend([0; 64]);
    let decoder = Decoder::new(std::io::Cursor::new(data)).unwrap();
    assert_eq!(decoder.count(), 32);
}
