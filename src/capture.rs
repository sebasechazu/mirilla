//! Capture sources, recording settings and picture helpers. The capture session itself is
//! platform code (`platform::capture`).

use crate::config::{EncoderPreference, Quality, Resolution, VideoCodec};

pub use crate::platform::capture::{Session, list_audio_apps, list_sources};
pub use crate::platform::programs::Programs;
pub use crate::platform::capture::default_canvas;
pub use crate::platform::capture::window_open;

/// Asks for a repaint, for a new picture to show. Pictures only come when the canvas changed and
/// the window is shown (see `Shared::preview_hidden`), so a still screen costs nothing.
pub fn repaint_for_picture(ctx: &eframe::egui::Context) {
    // At once: a repaint asked for 1 ms later waits for the next timer tick, up to 15.6 ms on
    // Windows, which made the preview uneven.
    ctx.request_repaint();
}

/// Preview width until the UI reports how wide the preview is drawn.
pub(crate) const PREVIEW_DEFAULT_WIDTH: usize = 640;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceId {
    Monitor(isize),
    Window(isize),
}

#[derive(Clone, Debug)]
pub struct Source {
    pub id: SourceId,
    pub label: String,
}

/// An application whose audio can be captured on its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioApp {
    /// Executable name, e.g. "Spotify.exe": what the settings remember.
    pub exe: String,
    pub title: String,
}

/// What makes the video: the codec, the encoder and the graphics card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoChoice {
    pub codec: VideoCodec,
    pub encoder: EncoderPreference,
    /// The adapter LUID the canvas is drawn and encoded on; `None` is the captured screen's.
    pub adapter: Option<u64>,
}

#[derive(Clone)]
pub struct RecordConfig {
    pub quality: Quality,
    pub resolution: Resolution,
    pub audio: bool,
    /// Audio tracks recorded (1 to 4).
    pub audio_tracks: usize,
    /// Also the audio of the Twitch VOD, for the stream alone.
    pub vod_audio: bool,
    pub bitrate_override: Option<u32>,
    pub cbr: bool,
    pub keyframe_secs: u32,
    pub audio_bitrate: u32,
    /// Codec, encoder and graphics card.
    pub video: VideoChoice,
}

impl RecordConfig {
    /// The video bitrate the encoder is set to for an `output`-sized recording at `fps`.
    pub fn video_bitrate(&self, output: (u32, u32), fps: u32) -> u32 {
        self.bitrate_override.unwrap_or_else(|| self.quality.bitrate(output.0, output.1, fps))
    }
}

/// The encoder settings a running session was started with: what a stream joining it really
/// sends, whichever output started it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodingProfile {
    pub quality: Quality,
    pub bitrate_override: Option<u32>,
    pub cbr: bool,
    pub keyframe_secs: u32,
    pub audio_bitrate: u32,
    /// The audio of the Twitch VOD is made too.
    pub vod_audio: bool,
    pub fps: u32,
    /// The video codec (H.264 whenever a stream may join).
    pub codec: VideoCodec,
    /// Made from the stream settings (for a stream, or with "use the stream settings for
    /// recordings"), so a stream can always join it.
    pub stream_settings: bool,
}

impl EncodingProfile {
    pub fn new(rec: &RecordConfig, fps: u32, stream_settings: bool) -> Self {
        Self {
            quality: rec.quality,
            bitrate_override: rec.bitrate_override,
            cbr: rec.cbr,
            keyframe_secs: rec.keyframe_secs,
            audio_bitrate: rec.audio_bitrate,
            vod_audio: rec.audio && rec.vod_audio,
            fps,
            codec: rec.video.codec,
            stream_settings,
        }
    }

    /// The video bitrate, in bits a second, for an `output`-sized picture.
    pub fn video_bitrate(&self, output: (u32, u32)) -> u32 {
        self.bitrate_override.unwrap_or_else(|| self.quality.bitrate(output.0, output.1, self.fps))
    }
}

pub struct PreviewFrame {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
    pub seq: u64,
}

/// How big the canvas a session draws on is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasSetup {
    /// The source's size, region or 16:9 widening, known from its first picture (and scaled by
    /// the output resolution), as before scenes.
    FromSource,
    /// This size, from the start; `scale` says whether the output resolution scales it (not a
    /// vertical canvas, which is its own resolution).
    Fixed { size: (u32, u32), scale: bool },
}

pub struct SessionOptions {
    /// The screen or window captured; none for a scene without one.
    pub source: Option<SourceId>,
    pub fps: u32,
    pub cursor: bool,
    /// Preview updates per second; 0 disables the preview.
    pub preview_fps: u32,
    pub record: Option<RecordConfig>,
    pub canvas: CanvasSetup,
    /// What is drawn on the canvas.
    pub composition: crate::scene::Composition,
}

/// Converts BGRA rows (`pitch` bytes apart) into tightly packed opaque RGBA.
pub(crate) fn bgra_to_rgba(bgra: &[u8], width: usize, height: usize, pitch: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in bgra.chunks(pitch).take(height) {
        for px in row[..width * 4].as_chunks::<4>().0 {
            rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
        }
    }
    rgba
}

/// Writes an RGBA image as PNG.
pub fn write_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_rows_with_padding_become_packed_rgba() {
        // 2×2 image, rows padded to 12 bytes.
        let bgra = [1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, 9, 10, 11, 12, 13, 14, 15, 16, 0, 0, 0, 0];
        assert_eq!(
            bgra_to_rgba(&bgra, 2, 2, 12),
            [3, 2, 1, 255, 7, 6, 5, 255, 11, 10, 9, 255, 15, 14, 13, 255]
        );
    }

    #[test]
    fn png_round_trips() {
        let path = std::env::temp_dir().join(format!("mirilla-test-{}.png", std::process::id()));
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
        write_png(&path, 2, 2, &rgba).unwrap();
        let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut out = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut out).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((info.width, info.height), (2, 2));
        assert_eq!(out, rgba);
    }
}
