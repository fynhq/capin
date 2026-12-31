mod config;
mod cursor;
pub mod sidecar;
mod timing;
mod yuv;

pub use config::{
    CursorHighlight, FRAME_RATE, PREFERRED_VIDEO_CODECS, RecordConfig, RecordError, VIDEO_QUALITY,
    VideoCodec, peak_bitrate, video_bitrate,
};
pub use cursor::{CURSOR_HIGHLIGHT_ALPHA, CURSOR_HIGHLIGHT_RADIUS, paint_cursor_highlight_bgra};
pub use sidecar::{
    CursorSample, CursorTrack, MAX_CURSOR_SAMPLES, RecordingParams, SIDECAR_SCHEMA, SidecarError,
    SidecarStore, SidecarTarget,
};
pub use timing::{FrameDecision, FrameTimeline, MAX_GAP_FILL_FRAMES, gap_fill_count};
pub use yuv::{bgra_to_nv12, nv12_len};
