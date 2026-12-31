use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Media::MediaFoundation::MFGetSystemTime;

use core_record::{
    CURSOR_HIGHLIGHT_ALPHA, CURSOR_HIGHLIGHT_RADIUS, CursorHighlight, CursorSample, CursorTrack,
    FRAME_RATE, FrameDecision, FrameTimeline, RecordConfig, VideoCodec, gap_fill_count,
    paint_cursor_highlight_bgra,
};
use core_types::{CaptureTarget, PhysicalRect, PhysicalSize};
use platform_capture::platform_backend;
use windows_capture::capture::{CaptureControl, Context, GraphicsCaptureApiHandler};
use windows_capture::frame::Frame;
use windows_capture::graphics_capture_api::InternalCaptureControl;
use windows_capture::monitor::Monitor;
use windows_capture::settings::{
    ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
    MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings as CaptureSettings,
};
use windows_capture::window::Window;

use crate::Flags;

mod encoder;

#[derive(Clone, Copy, Debug)]
enum Source {
    Monitor,
    Region(PhysicalRect),
    Window,
}

#[derive(Clone)]
struct CaptureInfo {
    source: Source,
    output_size: (u32, u32),
    output: PathBuf,
    final_output: PathBuf,
    include_cursor: bool,
    cursor_highlight: Option<CursorHighlight>,
    cursor_space: CursorSpace,
    cursor_track: Option<Arc<Mutex<CursorTrack>>>,
    shared: Arc<Flags>,
}

#[derive(Clone, Copy, Debug)]
enum CursorSpace {
    Screen {
        origin_x: i32,
        origin_y: i32,
        width: u32,
        height: u32,
        dpi: f32,
    },
    Window {
        hwnd: isize,
        dpi: f32,
    },
}

impl CursorSpace {
    fn dpi(self) -> f32 {
        match self {
            Self::Screen { dpi, .. } | Self::Window { dpi, .. } => dpi.clamp(1.0, 4.0),
        }
    }

    fn cursor_in_frame(self, width: u32, height: u32) -> Option<(f32, f32)> {
        let (cursor_x, cursor_y) = platform_window::cursor_screen_position()?;
        self.point_in_frame(width, height, cursor_x, cursor_y)
    }

    fn point_in_frame(
        self,
        width: u32,
        height: u32,
        cursor_x: i32,
        cursor_y: i32,
    ) -> Option<(f32, f32)> {
        match self {
            Self::Screen {
                origin_x,
                origin_y,
                width: source_width,
                height: source_height,
                ..
            } => {
                let scale_x = width as f32 / source_width.max(1) as f32;
                let scale_y = height as f32 / source_height.max(1) as f32;
                let x = (cursor_x - origin_x) as f32 * scale_x;
                let y = (cursor_y - origin_y) as f32 * scale_y;
                in_frame(width, height, x, y)
            }
            Self::Window { hwnd, .. } => {
                let (left, top, source_width, source_height) = window_rect(hwnd)?;
                let scale_x = width as f32 / source_width.max(1) as f32;
                let scale_y = height as f32 / source_height.max(1) as f32;
                let x = (cursor_x - left) as f32 * scale_x;
                let y = (cursor_y - top) as f32 * scale_y;
                in_frame(width, height, x, y)
            }
        }
    }
}

fn in_frame(width: u32, height: u32, x: f32, y: f32) -> Option<(f32, f32)> {
    (x >= 0.0 && y >= 0.0 && x < width as f32 && y < height as f32).then_some((x, y))
}

#[derive(Clone, Copy)]
struct TraceSample {
    ticks: i64,
    x: i32,
    y: i32,
}

struct CursorTrace {
    samples: Mutex<VecDeque<TraceSample>>,
}

impl CursorTrace {
    fn start(shared: Arc<Flags>) -> Arc<Self> {
        let trace = Arc::new(Self {
            samples: Mutex::new(VecDeque::new()),
        });
        let thread_trace = Arc::clone(&trace);
        std::thread::Builder::new()
            .name("capin-cursor-trace".to_owned())
            .spawn(move || {
                while !shared.stop_requested() && !shared.is_finished() {
                    if let Some((x, y)) = platform_window::cursor_screen_position() {
                        // SAFETY: MFGetSystemTime has no preconditions.
                        let ticks = unsafe { MFGetSystemTime() };
                        if let Ok(mut samples) = thread_trace.samples.lock() {
                            samples.push_back(TraceSample { ticks, x, y });
                            while samples.len() > 400 {
                                samples.pop_front();
                            }
                        }
                    }
                    std::thread::sleep(Duration::from_millis(4));
                }
            })
            .ok();
        trace
    }

    fn position_at(&self, ticks: i64) -> Option<(i32, i32)> {
        let samples = self.samples.lock().ok()?;
        samples
            .iter()
            .min_by_key(|sample| sample.ticks.abs_diff(ticks))
            .map(|sample| (sample.x, sample.y))
    }
}

pub(crate) fn start(
    config: RecordConfig,
    output: PathBuf,
    temp: PathBuf,
    shared: Arc<Flags>,
    cursor_track: Option<Arc<Mutex<CursorTrack>>>,
) -> Result<(), String> {
    if let CaptureTarget::Region(region) = config.target
        && (region.rect.size.width == 0 || region.rect.size.height == 0)
    {
        return Err("empty recording region".to_owned());
    }

    let monitors = platform_backend().monitors().unwrap_or_default();
    let windows = if matches!(config.target, CaptureTarget::Window(_)) {
        platform_backend().windows().unwrap_or_default()
    } else {
        Vec::new()
    };
    match config.target {
        CaptureTarget::Region(region) => {
            let monitor = find_monitor(region.monitor.raw())?;
            let monitor_info = monitors
                .iter()
                .find(|info| info.id == region.monitor)
                .ok_or_else(|| "the monitor to record no longer exists".to_owned())?;
            let cursor_space = CursorSpace::Screen {
                origin_x: monitor_info.bounds.origin.x + region.rect.origin.x,
                origin_y: monitor_info.bounds.origin.y + region.rect.origin.y,
                width: region.rect.size.width,
                height: region.rect.size.height,
                dpi: monitor_info.scale.get(),
            };
            let output_size = (
                aligned_span(region.rect.origin.x, region.rect.size.width),
                aligned_span(region.rect.origin.y, region.rect.size.height),
            );
            let info = CaptureInfo {
                source: Source::Region(region.rect),
                output_size,
                output: temp,
                final_output: output,
                include_cursor: config.include_cursor,
                cursor_highlight: config.cursor_highlight,
                cursor_space,
                cursor_track: cursor_track.clone(),
                shared,
            };
            spawn_monitor(monitor, info)
        }
        CaptureTarget::Monitor(id) => {
            let monitor = find_monitor(id.raw())?;
            let monitor_info = monitors
                .iter()
                .find(|info| info.id == id)
                .ok_or_else(|| "the monitor to record no longer exists".to_owned())?;
            let cursor_space = CursorSpace::Screen {
                origin_x: monitor_info.bounds.origin.x,
                origin_y: monitor_info.bounds.origin.y,
                width: monitor_info.bounds.size.width,
                height: monitor_info.bounds.size.height,
                dpi: monitor_info.scale.get(),
            };
            let output_size = (
                monitor_info.bounds.size.width & !1,
                monitor_info.bounds.size.height & !1,
            );
            let info = CaptureInfo {
                source: Source::Monitor,
                output_size,
                output: temp,
                final_output: output,
                include_cursor: config.include_cursor,
                cursor_highlight: config.cursor_highlight,
                cursor_space,
                cursor_track: cursor_track.clone(),
                shared,
            };
            spawn_monitor(monitor, info)
        }
        CaptureTarget::Window(id) => {
            let raw = id.raw() as usize as *mut std::ffi::c_void;
            let window = Window::from_raw_hwnd(raw);
            let cursor_space = CursorSpace::Window {
                hwnd: id.raw() as isize,
                dpi: windows
                    .iter()
                    .find(|info| info.id == id)
                    .map_or(1.0, |info| info.scale.get()),
            };
            let window_size = windows
                .iter()
                .find(|info| info.id == id)
                .map(|info| info.bounds.size)
                .or_else(|| {
                    window_rect(id.raw() as isize)
                        .map(|(_, _, width, height)| PhysicalSize::new(width, height))
                })
                .ok_or_else(|| "the recording target no longer exists".to_owned())?;
            let output_size = (window_size.width & !1, window_size.height & !1);
            let info = CaptureInfo {
                source: Source::Window,
                output_size,
                output: temp,
                final_output: output,
                include_cursor: config.include_cursor,
                cursor_highlight: config.cursor_highlight,
                cursor_space,
                cursor_track: cursor_track.clone(),
                shared,
            };
            spawn_window(window, info)
        }
    }
}

fn find_monitor(raw: u64) -> Result<Monitor, String> {
    Monitor::enumerate()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|monitor| monitor.as_raw_hmonitor() as usize as u64 == raw)
        .ok_or_else(|| "the monitor to record no longer exists".to_owned())
}

fn spawn_monitor(monitor: Monitor, info: CaptureInfo) -> Result<(), String> {
    let shared = Arc::clone(&info.shared);
    let cursor = cursor_settings(info.include_cursor || info.cursor_highlight.is_some());
    let settings = CaptureSettings::new(
        monitor,
        cursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default,
        interval(FRAME_RATE),
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        info,
    );
    let control = Recorder::start_free_threaded(settings).map_err(|error| error.to_string())?;
    supervise(control, shared);
    Ok(())
}

fn spawn_window(window: Window, info: CaptureInfo) -> Result<(), String> {
    let shared = Arc::clone(&info.shared);
    let cursor = cursor_settings(info.include_cursor || info.cursor_highlight.is_some());
    let settings = CaptureSettings::new(
        window,
        cursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default,
        interval(FRAME_RATE),
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        info,
    );
    let control = Recorder::start_free_threaded(settings).map_err(|error| error.to_string())?;
    supervise(control, shared);
    Ok(())
}

fn supervise(
    control: CaptureControl<Recorder, Box<dyn std::error::Error + Send + Sync>>,
    shared: Arc<Flags>,
) {
    while !shared.stop_requested() {
        if shared.finished.load(Ordering::Acquire) {
            let _ = control.wait();
            return;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    if let Err(error) = control.stop() {
        shared.fail(error.to_string());
    }
}

fn interval(fps: u32) -> MinimumUpdateIntervalSettings {
    MinimumUpdateIntervalSettings::Custom(Duration::from_millis(1000 / u64::from(fps.max(1))))
}

fn cursor_settings(include_cursor: bool) -> CursorCaptureSettings {
    if include_cursor {
        CursorCaptureSettings::WithCursor
    } else {
        CursorCaptureSettings::WithoutCursor
    }
}

fn aligned_span(origin: i32, length: u32) -> u32 {
    let start = i64::from(origin).max(0);
    let end = (i64::from(origin) + i64::from(length)).max(0);
    let span = u64::try_from(end - start).unwrap_or(0);
    (span.min(u64::from(u32::MAX)) as u32) & !1
}

fn create_encoder(
    width: u32,
    height: u32,
    output: &Path,
) -> Result<(encoder::Encoder, VideoCodec, bool), String> {
    encoder::create(width, height, output)
}

fn window_rect(hwnd: isize) -> Option<(i32, i32, u32, u32)> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

    let handle = HWND(hwnd as *mut std::ffi::c_void);
    let mut rect = RECT::default();
    let dwm = unsafe {
        DwmGetWindowAttribute(
            handle,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if dwm.is_err() && unsafe { GetWindowRect(handle, &mut rect) }.is_err() {
        return None;
    }
    Some((
        rect.left,
        rect.top,
        (rect.right - rect.left).max(1) as u32,
        (rect.bottom - rect.top).max(1) as u32,
    ))
}

struct Recorder {
    encoder: Option<encoder::Encoder>,
    output_size: (u32, u32),
    frame_front: Vec<u8>,
    frame_back: Vec<u8>,
    packed: Vec<u8>,
    last_index: Option<u64>,
    last_pts: i64,
    frame_ticks: i64,
    timeline: FrameTimeline,
    flags: CaptureInfo,
    cursor_trace: Option<Arc<CursorTrace>>,
    track_cursor: bool,
}

impl GraphicsCaptureApiHandler for Recorder {
    type Flags = CaptureInfo;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        let (width, height) = ctx.flags.output_size;
        if width == 0 || height == 0 {
            let message = "the recording target is too small to record".to_owned();
            ctx.flags.shared.fail(message.clone());
            let _ = std::fs::remove_file(&ctx.flags.output);
            return Err(std::io::Error::other(message).into());
        }
        let (encoder, codec, quality) = match create_encoder(width, height, &ctx.flags.output) {
            Ok(created) => created,
            Err(error) => {
                ctx.flags.shared.fail(error.clone());
                let _ = std::fs::remove_file(&ctx.flags.output);
                return Err(std::io::Error::other(error).into());
            }
        };
        if !quality {
            ctx.flags
                .shared
                .warn("quality rate control is unavailable; recorded with a fixed bitrate");
        }
        crate::note_codec_fallback(&ctx.flags.shared, codec);
        let track_cursor = ctx.flags.cursor_track.is_some()
            && (ctx.flags.include_cursor || ctx.flags.cursor_highlight.is_some());
        let cursor_trace = (ctx.flags.cursor_highlight.is_some() || track_cursor)
            .then(|| CursorTrace::start(Arc::clone(&ctx.flags.shared)));
        ctx.flags.shared.restart_started();
        Ok(Self {
            encoder: Some(encoder),
            output_size: (width, height),
            frame_front: Vec::new(),
            frame_back: Vec::new(),
            packed: Vec::new(),
            last_index: None,
            last_pts: 0,
            frame_ticks: 10_000_000 / i64::from(FRAME_RATE),
            timeline: FrameTimeline::new(),
            flags: ctx.flags,
            cursor_trace,
            track_cursor,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        capture_control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        if self.flags.shared.stop_requested() {
            return Ok(());
        }
        if self.flags.shared.is_paused() {
            return Ok(());
        }

        let raw_ticks = match frame.timestamp() {
            Ok(timestamp) => timestamp.Duration,
            Err(error) => {
                self.flags
                    .shared
                    .fail(format!("frame timestamp unavailable: {error}"));
                capture_control.stop();
                return Ok(());
            }
        };
        let paused_ticks = (self.flags.shared.paused_duration().as_nanos() / 100) as i64;
        let adjusted = raw_ticks.saturating_sub(paused_ticks).max(0);
        let adjusted = Duration::from_nanos((adjusted as u64).saturating_mul(100));
        let FrameDecision::Encode { index, .. } = self.timeline.submit(adjusted) else {
            return Ok(());
        };

        let (x0, y0, x1, y1) = match self.flags.source {
            Source::Region(region) => {
                let x0 = region.origin.x.max(0) as u32;
                let y0 = region.origin.y.max(0) as u32;
                let x1 = (region.origin.x + region.size.width as i32).max(0) as u32;
                let y1 = (region.origin.y + region.size.height as i32).max(0) as u32;
                (x0, y0, x1, y1)
            }
            Source::Monitor | Source::Window => (0, 0, frame.width(), frame.height()),
        };
        if x0 >= x1 || y0 >= y1 || x1 > frame.width() || y1 > frame.height() {
            self.flags
                .shared
                .fail("the recording target changed size; stop and start again");
            capture_control.stop();
            return Ok(());
        }
        let x1 = x0 + ((x1 - x0) & !1);
        let y1 = y0 + ((y1 - y0) & !1);
        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }

        let width = x1 - x0;
        let height = y1 - y0;
        if self.output_size != (width, height) {
            self.flags
                .shared
                .fail("the recording target changed size; stop and start again");
            capture_control.stop();
            return Ok(());
        }

        let row = width as usize * 4;
        let frame_len = row * height as usize;
        if self.frame_back.len() != frame_len {
            self.frame_back.resize(frame_len, 0);
        }

        let buffer = match frame.buffer_crop(x0, y0, x1, y1) {
            Ok(buffer) => buffer,
            Err(error) => {
                self.flags
                    .shared
                    .fail(format!("frame crop failed: {error}"));
                capture_control.stop();
                return Ok(());
            }
        };
        let mut packed = std::mem::take(&mut self.packed);
        let data = buffer.as_nopadding_buffer(&mut packed);
        if data.len() < frame_len {
            self.packed = packed;
            return Ok(());
        }
        for (y, chunk) in self.frame_back.chunks_exact_mut(row).enumerate() {
            let source = (height as usize - 1 - y) * row;
            chunk.copy_from_slice(&data[source..source + row]);
        }
        self.packed = packed;

        let highlight = self.flags.cursor_highlight;
        let wants_cursor = highlight.is_some() || self.track_cursor;
        let cursor = if wants_cursor {
            self.cursor_trace
                .as_ref()
                .and_then(|trace| trace.position_at(raw_ticks))
                .and_then(|(x, y)| self.flags.cursor_space.point_in_frame(width, height, x, y))
                .or_else(|| self.flags.cursor_space.cursor_in_frame(width, height))
        } else {
            None
        };
        if let (Some(highlight), Some((cursor_x, cursor_y))) = (highlight, cursor) {
            let radius = CURSOR_HIGHLIGHT_RADIUS * self.flags.cursor_space.dpi();
            let buffer_y = height as f32 - cursor_y;
            paint_cursor_highlight_bgra(
                &mut self.frame_back,
                width,
                height,
                cursor_x,
                buffer_y,
                radius,
                highlight.color,
                CURSOR_HIGHLIGHT_ALPHA,
            );
        }
        if self.track_cursor
            && let Some(track) = self.flags.cursor_track.as_ref()
        {
            let pts_ms = u32::try_from(index.saturating_mul(1000) / u64::from(FRAME_RATE))
                .unwrap_or(u32::MAX);
            let (x, y, visible) = cursor.map_or((0.0, 0.0, false), |(x, y)| (x, y, true));
            if let Ok(mut track) = track.lock() {
                track.push(CursorSample {
                    pts_ms,
                    x,
                    y,
                    visible,
                });
            }
        }

        let pts = (index as i64).saturating_mul(self.frame_ticks);
        let Some(encoder) = self.encoder.as_mut() else {
            return Ok(());
        };
        let mut send_result: Result<(), String> = Ok(());
        if let Some(previous) = self.last_index {
            let fill = gap_fill_count(previous, index);
            for offset in 1..=fill {
                let fill_pts = i64::try_from(previous.saturating_add(offset))
                    .map_or(i64::MAX, |slot| slot.saturating_mul(self.frame_ticks));
                send_result = encoder.send(&self.frame_front, fill_pts);
                if send_result.is_err() {
                    break;
                }
            }
        }
        if send_result.is_ok() {
            send_result = encoder.send(&self.frame_back, pts);
        }
        if let Err(error) = send_result {
            self.flags.shared.fail(error);
            capture_control.stop();
            return Ok(());
        }
        self.last_index = Some(index);
        self.last_pts = pts;
        std::mem::swap(&mut self.frame_front, &mut self.frame_back);
        Ok(())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if self
            .flags
            .shared
            .error
            .lock()
            .map(|slot| slot.is_some())
            .unwrap_or(false)
        {
            self.encoder = None;
            let _ = std::fs::remove_file(&self.flags.output);
            return;
        }

        let Some(mut encoder) = self.encoder.take() else {
            self.flags
                .shared
                .fail("no frames were captured before the recording stopped");
            let _ = std::fs::remove_file(&self.flags.output);
            return;
        };

        if self.frame_front.is_empty() {
            drop(encoder);
            self.flags
                .shared
                .fail("no frames were captured before the recording stopped");
            let _ = std::fs::remove_file(&self.flags.output);
            return;
        }

        let buffer = std::mem::take(&mut self.frame_front);
        let elapsed_ticks = (self.flags.shared.elapsed_active().as_nanos() / 100) as i64;
        let final_pts = elapsed_ticks.max(self.last_pts.saturating_add(self.frame_ticks));
        if let Err(error) = encoder.send(&buffer, final_pts) {
            self.flags.shared.fail(error.to_string());
            let _ = std::fs::remove_file(&self.flags.output);
            return;
        }

        if let Err(error) = encoder.finish() {
            self.flags.shared.fail(error.to_string());
            let _ = std::fs::remove_file(&self.flags.output);
            return;
        }
        if let Err(error) = crate::mp4::inject_metadata(&self.flags.output) {
            self.flags
                .shared
                .warn(format!("recording metadata skipped: {error}"));
        }

        if let Err(error) = std::fs::rename(&self.flags.output, &self.flags.final_output) {
            self.flags
                .shared
                .fail(format!("failed to publish the recording: {error}"));
            let _ = std::fs::remove_file(&self.flags.output);
            return;
        }
        self.flags.shared.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::{aligned_span, in_frame};

    #[test]
    fn aligned_span_matches_the_region_crop() {
        assert_eq!(aligned_span(0, 1535), 1534);
        assert_eq!(aligned_span(378, 1535), 1534);
        assert_eq!(aligned_span(12, 736), 736);
        assert_eq!(aligned_span(-4, 10), 6);
        assert_eq!(aligned_span(-8, 4), 0);
        assert_eq!(aligned_span(10, 0), 0);
    }

    #[test]
    fn cursor_samples_stay_inside_the_frame() {
        assert_eq!(in_frame(100, 50, 0.0, 0.0), Some((0.0, 0.0)));
        assert_eq!(in_frame(100, 50, 99.5, 49.5), Some((99.5, 49.5)));
        assert_eq!(in_frame(100, 50, -0.1, 10.0), None);
        assert_eq!(in_frame(100, 50, 10.0, -0.1), None);
        assert_eq!(in_frame(100, 50, 100.0, 10.0), None);
        assert_eq!(in_frame(100, 50, 10.0, 50.0), None);
    }
}
