use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use core_record::{
    FRAME_RATE, RecordConfig, SIDECAR_SCHEMA, VIDEO_QUALITY, sidecar::CursorTrack,
    sidecar::RecordingParams, sidecar::SidecarStore, sidecar::SidecarTarget,
};
use core_types::CaptureTarget;

use crate::logging::{log_debug, log_warn};

fn store() -> Option<SidecarStore> {
    crate::paths::recording_sidecars_dir().map(SidecarStore::new)
}

pub(crate) fn prune_orphans() {
    let Some(store) = store() else {
        return;
    };
    let removed = store.prune_orphans();
    if removed > 0 {
        log_debug!(
            "record",
            "pruned {removed} recording sidecar directories whose video is gone"
        );
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn write(
    video: &Path,
    config: &RecordConfig,
    track: &CursorTrack,
    duration: Duration,
    created_at_ms: u64,
) {
    let Some(store) = store() else {
        log_warn!(
            "record",
            "recording sidecar skipped: the app data directory is unavailable"
        );
        return;
    };
    let params = RecordingParams {
        schema: SIDECAR_SCHEMA,
        app_version: crate::build_info::version_label(),
        platform: std::env::consts::OS.to_owned(),
        created_at_ms,
        duration_ms: u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
        video: video.to_string_lossy().into_owned(),
        target: sidecar_target(config.target),
        fps: FRAME_RATE,
        quality: VIDEO_QUALITY,
        include_cursor: config.include_cursor,
        cursor_highlight: config.cursor_highlight.map(|highlight| highlight.color),
        cursor_samples: u32::try_from(track.len()).unwrap_or(u32::MAX),
        cursor_truncated: track.truncated(),
    };
    match store.write(&params, track) {
        Ok(directory) => log_debug!(
            "record",
            "recording sidecar saved at {} ({} cursor samples)",
            directory.display(),
            track.len()
        ),
        Err(error) => log_warn!("record", "recording sidecar skipped: {error}"),
    }
}

fn sidecar_target(target: CaptureTarget) -> SidecarTarget {
    match target {
        CaptureTarget::Region(region) => SidecarTarget::Region {
            monitor: region.monitor.raw(),
            x: region.rect.origin.x,
            y: region.rect.origin.y,
            width: region.rect.size.width,
            height: region.rect.size.height,
        },
        CaptureTarget::Monitor(id) => SidecarTarget::Monitor { monitor: id.raw() },
        CaptureTarget::Window(id) => SidecarTarget::Window { window: id.raw() },
    }
}
