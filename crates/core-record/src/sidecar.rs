use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const SIDECAR_SCHEMA: u32 = 1;
pub const MAX_CURSOR_SAMPLES: usize = 1_000_000;

const CURSOR_MAGIC: [u8; 8] = *b"CAPINCUR";
const CURSOR_VERSION: u16 = 1;
const CURSOR_HEADER_LEN: usize = 16;
const CURSOR_SAMPLE_LEN: usize = 16;
const HEADER_TRUNCATED: u16 = 1;
const SAMPLE_VISIBLE: u32 = 1;
const PARAMS_FILE: &str = "params.json";
const CURSOR_FILE: &str = "cursor.bin";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CursorSample {
    pub pts_ms: u32,
    pub x: f32,
    pub y: f32,
    pub visible: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CursorTrack {
    samples: Vec<CursorSample>,
    truncated: bool,
}

impl CursorTrack {
    pub fn push(&mut self, mut sample: CursorSample) {
        if self.samples.len() >= MAX_CURSOR_SAMPLES {
            self.truncated = true;
            return;
        }
        if !sample.x.is_finite() || !sample.y.is_finite() {
            sample.x = 0.0;
            sample.y = 0.0;
            sample.visible = false;
        }
        if let Some(last) = self.samples.last()
            && sample.pts_ms <= last.pts_ms
        {
            return;
        }
        self.samples.push(sample);
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn truncated(&self) -> bool {
        self.truncated
    }

    pub fn samples(&self) -> &[CursorSample] {
        &self.samples
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes =
            Vec::with_capacity(CURSOR_HEADER_LEN + self.samples.len() * CURSOR_SAMPLE_LEN);
        bytes.extend_from_slice(&CURSOR_MAGIC);
        bytes.extend_from_slice(&CURSOR_VERSION.to_le_bytes());
        let flags = if self.truncated { HEADER_TRUNCATED } else { 0 };
        bytes.extend_from_slice(&flags.to_le_bytes());
        bytes.extend_from_slice(&(self.samples.len() as u32).to_le_bytes());
        for sample in &self.samples {
            bytes.extend_from_slice(&sample.pts_ms.to_le_bytes());
            bytes.extend_from_slice(&sample.x.to_le_bytes());
            bytes.extend_from_slice(&sample.y.to_le_bytes());
            let flags = if sample.visible { SAMPLE_VISIBLE } else { 0 };
            bytes.extend_from_slice(&flags.to_le_bytes());
        }
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, SidecarError> {
        if bytes.len() < CURSOR_HEADER_LEN {
            return Err(SidecarError::Cursor("header is truncated".to_owned()));
        }
        if bytes[..CURSOR_MAGIC.len()] != CURSOR_MAGIC {
            return Err(SidecarError::Cursor("magic does not match".to_owned()));
        }
        let version = read_u16(&bytes[8..10]);
        if version != CURSOR_VERSION {
            return Err(SidecarError::Cursor(format!(
                "unsupported cursor track version {version}"
            )));
        }
        let flags = read_u16(&bytes[10..12]);
        let count = read_u32(&bytes[12..16]) as usize;
        if count > MAX_CURSOR_SAMPLES {
            return Err(SidecarError::Cursor(format!(
                "sample count {count} exceeds the limit"
            )));
        }
        let expected = CURSOR_HEADER_LEN + count * CURSOR_SAMPLE_LEN;
        if bytes.len() != expected {
            return Err(SidecarError::Cursor(format!(
                "expected {expected} bytes, found {}",
                bytes.len()
            )));
        }
        let mut samples = Vec::with_capacity(count);
        let (chunks, _) = bytes[CURSOR_HEADER_LEN..].as_chunks::<CURSOR_SAMPLE_LEN>();
        for chunk in chunks {
            let pts_ms = read_u32(chunk);
            let x = f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            let y = f32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
            if !x.is_finite() || !y.is_finite() {
                return Err(SidecarError::Cursor(
                    "sample coordinates are not finite".to_owned(),
                ));
            }
            let sample_flags = read_u32(&chunk[12..16]);
            samples.push(CursorSample {
                pts_ms,
                x,
                y,
                visible: sample_flags & SAMPLE_VISIBLE != 0,
            });
        }
        Ok(Self {
            samples,
            truncated: flags & HEADER_TRUNCATED != 0,
        })
    }
}

fn read_u16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn read_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingParams {
    pub schema: u32,
    pub app_version: String,
    pub platform: String,
    pub created_at_ms: u64,
    pub duration_ms: u64,
    pub video: String,
    pub target: SidecarTarget,
    pub fps: u32,
    pub quality: u32,
    pub include_cursor: bool,
    pub cursor_highlight: Option<u32>,
    pub cursor_samples: u32,
    pub cursor_truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SidecarTarget {
    Region {
        monitor: u64,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    },
    Monitor {
        monitor: u64,
    },
    Window {
        window: u64,
    },
}

#[derive(Debug, Error)]
pub enum SidecarError {
    #[error("sidecar io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("sidecar json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid cursor track: {0}")]
    Cursor(String),
    #[error("unsupported sidecar schema: {0}")]
    Schema(u32),
}

#[derive(Clone, Debug)]
pub struct SidecarStore {
    root: PathBuf,
}

impl SidecarStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn write(
        &self,
        params: &RecordingParams,
        track: &CursorTrack,
    ) -> Result<PathBuf, SidecarError> {
        let mut params = params.clone();
        params.video = normalized_video(Path::new(&params.video))
            .to_string_lossy()
            .into_owned();
        params.schema = SIDECAR_SCHEMA;
        params.cursor_samples = u32::try_from(track.len()).unwrap_or(u32::MAX);
        params.cursor_truncated = track.truncated();
        let directory = self.root.join(session_key(Path::new(&params.video)));
        std::fs::create_dir_all(&directory)?;
        write_atomic(&directory.join(CURSOR_FILE), &track.encode())?;
        write_atomic(
            &directory.join(PARAMS_FILE),
            &serde_json::to_vec_pretty(&params)?,
        )?;
        Ok(directory)
    }

    pub fn load(&self, video: &Path) -> Result<(RecordingParams, CursorTrack), SidecarError> {
        let video = normalized_video(video);
        let directory = self.root.join(session_key(&video));
        let params: RecordingParams =
            serde_json::from_slice(&std::fs::read(directory.join(PARAMS_FILE))?)?;
        if params.schema > SIDECAR_SCHEMA {
            return Err(SidecarError::Schema(params.schema));
        }
        let cursor = CursorTrack::decode(&std::fs::read(directory.join(CURSOR_FILE))?)?;
        Ok((params, cursor))
    }

    pub fn prune_orphans(&self) -> usize {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return 0;
        };
        let mut removed = 0;
        for entry in entries.flatten() {
            if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                continue;
            }
            let directory = entry.path();
            let keep = std::fs::read(directory.join(PARAMS_FILE))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<RecordingParams>(&bytes).ok())
                .is_some_and(|params| {
                    params.schema > SIDECAR_SCHEMA || Path::new(&params.video).exists()
                });
            if !keep && std::fs::remove_dir_all(&directory).is_ok() {
                removed += 1;
            }
        }
        removed
    }
}

fn normalized_video(video: &Path) -> PathBuf {
    if video.is_absolute() {
        video.to_path_buf()
    } else {
        std::path::absolute(video).unwrap_or_else(|_| video.to_path_buf())
    }
}

fn session_key(video: &Path) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &byte in video.to_string_lossy().as_bytes() {
        let byte = if cfg!(windows) {
            byte.to_ascii_lowercase()
        } else {
            byte
        };
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes)?;
    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "capin-sidecar-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn params(video: &Path) -> RecordingParams {
        RecordingParams {
            schema: SIDECAR_SCHEMA,
            app_version: "Capin test".to_owned(),
            platform: "test".to_owned(),
            created_at_ms: 1,
            duration_ms: 2_000,
            video: video.to_string_lossy().into_owned(),
            target: SidecarTarget::Region {
                monitor: 1,
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            fps: 30,
            quality: 65,
            include_cursor: true,
            cursor_highlight: Some(0xFFCC00),
            cursor_samples: 3,
            cursor_truncated: false,
        }
    }

    #[test]
    fn cursor_track_round_trips() {
        let mut track = CursorTrack::default();
        track.push(CursorSample {
            pts_ms: 0,
            x: 10.0,
            y: 20.0,
            visible: true,
        });
        track.push(CursorSample {
            pts_ms: 33,
            x: 11.5,
            y: 21.5,
            visible: false,
        });
        let decoded = CursorTrack::decode(&track.encode()).unwrap();
        assert_eq!(decoded, track);
        assert!(!decoded.truncated());
    }

    #[test]
    fn push_sanitizes_non_finite_samples_and_skips_duplicate_timestamps() {
        let mut track = CursorTrack::default();
        track.push(CursorSample {
            pts_ms: 10,
            x: 1.0,
            y: 2.0,
            visible: true,
        });
        track.push(CursorSample {
            pts_ms: 10,
            x: 9.0,
            y: 9.0,
            visible: true,
        });
        track.push(CursorSample {
            pts_ms: 20,
            x: f32::NAN,
            y: f32::INFINITY,
            visible: true,
        });
        assert_eq!(track.len(), 2);
        assert_eq!(
            track.samples()[1],
            CursorSample {
                pts_ms: 20,
                x: 0.0,
                y: 0.0,
                visible: false,
            }
        );
    }

    #[test]
    fn decode_rejects_malformed_tracks() {
        assert!(CursorTrack::decode(&[]).is_err());
        let mut bytes = CursorTrack::default().encode();
        bytes[0] = b'X';
        assert!(CursorTrack::decode(&bytes).is_err());
        let bytes = CursorTrack::default().encode();
        assert!(CursorTrack::decode(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn truncated_flag_round_trips() {
        let mut bytes = CursorTrack::default().encode();
        bytes[10..12].copy_from_slice(&HEADER_TRUNCATED.to_le_bytes());
        assert!(CursorTrack::decode(&bytes).unwrap().truncated());
    }

    #[test]
    fn store_round_trips_and_prunes_orphans() {
        let root = temp_dir("store");
        let video = root.join("recording.mp4");
        std::fs::write(&video, b"video").unwrap();
        let store = SidecarStore::new(root.join("sidecars"));
        let mut track = CursorTrack::default();
        track.push(CursorSample {
            pts_ms: 0,
            x: 4.0,
            y: 5.0,
            visible: true,
        });
        let directory = store.write(&params(&video), &track).unwrap();
        assert!(directory.join(PARAMS_FILE).is_file());
        assert!(directory.join(CURSOR_FILE).is_file());
        let (loaded_params, loaded_track) = store.load(&video).unwrap();
        assert_eq!(loaded_params.video, video.to_string_lossy());
        assert_eq!(loaded_track, track);
        assert_eq!(loaded_params.cursor_samples, 1);

        let missing = root.join("missing.mp4");
        store
            .write(&params(&missing), &CursorTrack::default())
            .unwrap();
        assert_eq!(store.prune_orphans(), 1);
        assert!(store.load(&video).is_ok());
        assert!(store.load(&missing).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn session_keys_are_stable_and_path_specific() {
        let first = Path::new("/tmp/capin/same.mp4");
        assert_eq!(session_key(first), session_key(first));
        assert_ne!(
            session_key(first),
            session_key(Path::new("/tmp/capin/other.mp4"))
        );
    }
}
