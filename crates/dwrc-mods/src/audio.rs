//! Sound from mods: WAV files played over the game's sound on the host
//! (`dwrc.audio`), for music and voices the game has no room for. They are
//! mixed into what the player hears after the console's sound chip, so the
//! console never hears them; with `dwrc.audio.mute_voices` /
//! `mute_cd` a mod leaves the game's own music out of what is heard while
//! the console plays it on as always (see `Spu::host_mute`).

use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The rate the console's sound comes out at.
pub const RATE: u32 = dwrc_psx::AUDIO_RATE;
/// Largest WAV file a mod may play.
pub const MAX_FILE: u64 = 256 << 20;
/// Sounds a mod may play at once.
pub const MAX_STREAMS: usize = 16;

/// A sound, decoded: interleaved stereo at [`RATE`].
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub samples: Vec<i16>,
}

impl Sound {
    /// Stereo frames.
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }
}

/// Reads a PCM WAV file (8, 16, 24 or 32-bit integer, or 32-bit float;
/// mono or stereo; any rate) and converts it to stereo at [`RATE`].
pub fn load_wav(path: &Path) -> Result<Sound> {
    let len = std::fs::metadata(path).with_context(|| path.display().to_string())?.len();
    if len > MAX_FILE {
        bail!("{} is larger than {} MiB", path.display(), MAX_FILE >> 20);
    }
    parse_wav(&std::fs::read(path)?).with_context(|| path.display().to_string())
}

pub fn parse_wav(d: &[u8]) -> Result<Sound> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        bail!("not a WAV file");
    }
    let (mut fmt, mut data) = (None, None);
    let mut pos = 12;
    while pos + 8 <= d.len() {
        let id = &d[pos..pos + 4];
        let n = u32::from_le_bytes(d[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body = &d[pos + 8..(pos + 8 + n).min(d.len())];
        match id {
            b"fmt " if body.len() >= 16 => fmt = Some(body),
            b"data" => data = Some(body),
            _ => {}
        }
        pos += 8 + n + (n & 1);
    }
    let (fmt, data) = (fmt.context("no fmt chunk")?, data.context("no data chunk")?);
    let u16_at = |i: usize| u16::from_le_bytes([fmt[i], fmt[i + 1]]);
    let mut tag = u16_at(0);
    let channels = u16_at(2) as usize;
    let rate = u32::from_le_bytes(fmt[4..8].try_into().unwrap());
    let bits = u16_at(14) as usize;
    if tag == 0xFFFE && fmt.len() >= 26 {
        tag = u16_at(24); // WAVE_FORMAT_EXTENSIBLE: the sub-format's first two bytes
    }
    if !(1..=2).contains(&channels) || rate == 0 || rate > 384_000 {
        bail!("{channels} channels at {rate} Hz: mono or stereo only");
    }
    let width = bits / 8;
    let sample = |b: &[u8]| -> f32 {
        match (tag, bits) {
            (1, 8) => (b[0] as f32 - 128.0) / 128.0,
            (1, 16) => i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
            (1, 24) => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
            (1, 32) => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
            (3, 32) => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            _ => f32::NAN,
        }
    };
    if width == 0 || sample(&[0, 0, 0, 0]).is_nan() {
        bail!("format {tag}, {bits} bits: PCM 8/16/24/32-bit or float 32-bit only");
    }
    let frame = width * channels;
    let src: Vec<[f32; 2]> = data
        .chunks_exact(frame)
        .map(|f| {
            let l = sample(&f[..width]);
            let r = if channels == 2 { sample(&f[width..]) } else { l };
            [l, r]
        })
        .collect();
    // To the console's rate, linearly.
    let n = (src.len() as u64 * RATE as u64 / rate as u64) as usize;
    if n > (MAX_FILE as usize) {
        bail!("too long");
    }
    let mut samples = Vec::with_capacity(n * 2);
    for i in 0..n {
        let t = i as f64 * rate as f64 / RATE as f64;
        let (k, f) = (t as usize, (t.fract()) as f32);
        let a = src[k.min(src.len() - 1)];
        let b = src[(k + 1).min(src.len() - 1)];
        for c in 0..2 {
            samples.push(((a[c] + (b[c] - a[c]) * f).clamp(-1.0, 1.0) * 32767.0) as i16);
        }
    }
    Ok(Sound { samples })
}

/// A sound playing.
#[derive(Debug, Clone)]
pub struct Stream {
    pub sound: Arc<Sound>,
    /// Next stereo frame.
    pub pos: usize,
    /// Where it starts again at the end (`None`: it stops).
    pub loop_from: Option<usize>,
    pub volume: f32,
}

/// The sounds one mod plays, and the game sound it leaves out.
#[derive(Debug, Default)]
pub struct Mixer {
    pub streams: HashMap<String, Stream>,
    /// Decoded files, by path.
    pub cache: HashMap<std::path::PathBuf, Arc<Sound>>,
    /// Sound chip voices left out of what is heard.
    pub mute_voices: u32,
    pub mute_cd: bool,
}

impl Mixer {
    /// Adds the playing sounds to `out` (interleaved stereo) and moves them on.
    pub fn mix(&mut self, out: &mut [i16]) {
        self.streams.retain(|_, s| {
            for o in out.chunks_exact_mut(2) {
                if s.pos >= s.sound.frames() {
                    match s.loop_from {
                        Some(f) if f < s.sound.frames() => s.pos = f,
                        _ => return false,
                    }
                }
                for c in 0..2 {
                    let v = o[c] as f32 + s.sound.samples[s.pos * 2 + c] as f32 * s.volume;
                    o[c] = v.clamp(-32768.0, 32767.0) as i16;
                }
                s.pos += 1;
            }
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(rate: u32, channels: u16, frames: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = frames.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut d = Vec::new();
        d.extend_from_slice(b"RIFF");
        d.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        d.extend_from_slice(b"WAVEfmt ");
        d.extend_from_slice(&16u32.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&channels.to_le_bytes());
        d.extend_from_slice(&rate.to_le_bytes());
        d.extend_from_slice(&(rate * 2 * channels as u32).to_le_bytes());
        d.extend_from_slice(&(2 * channels).to_le_bytes());
        d.extend_from_slice(&16u16.to_le_bytes());
        d.extend_from_slice(b"data");
        d.extend_from_slice(&(data.len() as u32).to_le_bytes());
        d.extend_from_slice(&data);
        d
    }

    #[test]
    fn wavs_come_out_stereo_at_the_console_rate() {
        // Mono at 22050 Hz: twice as many frames, both channels the same.
        let s = parse_wav(&wav(22050, 1, &[1000; 100])).unwrap();
        assert_eq!(s.frames(), 200);
        assert!(s.samples.iter().all(|&x| (x - 1000).abs() <= 1));
        let s = parse_wav(&wav(44100, 2, &[100, -100, 200, -200])).unwrap();
        assert_eq!(s.samples.len(), 4);
        assert!(parse_wav(b"RIFF....WAVE").is_err());
    }

    #[test]
    fn streams_mix_loop_and_end() {
        let sound = Arc::new(Sound { samples: vec![1000, -1000, 2000, -2000, 3000, -3000] });
        let mut m = Mixer::default();
        m.streams.insert("a".into(), Stream { sound: sound.clone(), pos: 0, loop_from: Some(1), volume: 1.0 });
        m.streams.insert("b".into(), Stream { sound, pos: 0, loop_from: None, volume: 0.5 });
        let mut out = vec![10i16; 10];
        m.mix(&mut out);
        // a: 1000 2000 3000 2000 3000; b: 500 1000 1500, then gone.
        assert_eq!(out.iter().step_by(2).copied().collect::<Vec<_>>(), vec![1510, 3010, 4510, 2010, 3010]);
        assert!(m.streams.contains_key("a") && !m.streams.contains_key("b"));
    }
}
