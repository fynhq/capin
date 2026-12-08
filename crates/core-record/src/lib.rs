mod config;
mod cursor;
mod timing;
mod yuv;

pub use config::{
    CursorHighlight, FRAME_RATE, PREFERRED_VIDEO_CODECS, RecordConfig, RecordError, VIDEO_QUALITY,
    VideoCodec, peak_bitrate, video_bitrate,
};
pub use cursor::{CURSOR_HIGHLIGHT_ALPHA, CURSOR_HIGHLIGHT_RADIUS, paint_cursor_highlight_bgra};
pub use timing::{FrameDecision, FrameTimeline};
pub use yuv::{bgra_to_nv12, nv12_len};
