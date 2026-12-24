use std::io::{Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use core_types::{PhysicalRect, RgbaFrame};
use objc2::rc::Retained;
use objc2::{AnyThread, ClassType};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSArray, NSDictionary, NSRange};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRequest,
    VNRequestTextRecognitionLevel,
};

use crate::{OcrChar, OcrError, OcrLine, build_line};

const MAX_VISION_CHARS: usize = 1024;
const MIN_LINE_CONFIDENCE: f32 = 0.5;

fn pixel_buffer(frame: &RgbaFrame) -> Result<Retained<CVPixelBuffer>, OcrError> {
    let width = frame.width() as usize;
    let height = frame.height() as usize;
    let mut out: *mut CVPixelBuffer = std::ptr::null_mut();
    // SAFETY: the output pointer is valid for the call; the returned buffer is +1 retained.
    let status = unsafe {
        CVPixelBufferCreate(
            None,
            width,
            height,
            kCVPixelFormatType_32BGRA,
            None,
            NonNull::from(&mut out),
        )
    };
    if status != 0 || out.is_null() {
        return Err(OcrError::Platform(format!(
            "CVPixelBufferCreate failed with status {status}"
        )));
    }
    // SAFETY: creation transferred ownership of the buffer to us.
    let buffer = unsafe { Retained::from_raw(out) }
        .ok_or_else(|| OcrError::Platform("invalid pixel buffer".to_owned()))?;
    // SAFETY: the buffer is exclusively owned and unlocked during the copy.
    unsafe {
        if CVPixelBufferLockBaseAddress(&buffer, CVPixelBufferLockFlags::empty()) != 0 {
            return Err(OcrError::Platform(
                "failed to lock the pixel buffer".to_owned(),
            ));
        }
        let row_bytes = CVPixelBufferGetBytesPerRow(&buffer);
        let base = CVPixelBufferGetBaseAddress(&buffer) as *mut u8;
        let packed = frame.packed_pixels();
        for y in 0..height {
            let target = base.add(y * row_bytes);
            for x in 0..width {
                let source = &packed[(y * width + x) * 4..(y * width + x) * 4 + 4];
                *target.add(x * 4) = source[2];
                *target.add(x * 4 + 1) = source[1];
                *target.add(x * 4 + 2) = source[0];
                *target.add(x * 4 + 3) = source[3];
            }
        }
        CVPixelBufferUnlockBaseAddress(&buffer, CVPixelBufferLockFlags::empty());
    }
    Ok(buffer)
}

fn recognize_in_process(frame: &RgbaFrame) -> Result<Vec<OcrLine>, OcrError> {
    let buffer = pixel_buffer(frame)?;
    let options = NSDictionary::new();
    let handler = unsafe {
        VNImageRequestHandler::initWithCVPixelBuffer_options(
            VNImageRequestHandler::alloc(),
            &buffer,
            &options,
        )
    };

    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    request.setUsesLanguageCorrection(true);
    request.setAutomaticallyDetectsLanguage(true);
    let requests = NSArray::from_slice(&[request.as_super() as &VNRequest]);
    handler
        .performRequests_error(&requests)
        .map_err(|error| OcrError::Platform(error.localizedDescription().to_string()))?;

    let mut lines = Vec::new();
    let frame_width = f64::from(frame.width());
    let frame_height = f64::from(frame.height());
    if let Some(results) = request.results() {
        for observation in results.iter() {
            let Some(candidate) = observation.topCandidates(1).iter().next() else {
                continue;
            };
            // SAFETY: both accessors read from a live result returned by Vision.
            let confidence = unsafe { observation.confidence() };
            let bounds = unsafe { observation.boundingBox() };
            if confidence < MIN_LINE_CONFIDENCE {
                continue;
            }
            if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
                continue;
            }
            let rect = normalized_rect(
                bounds.origin.x,
                bounds.origin.y,
                bounds.size.width,
                bounds.size.height,
                frame_width,
                frame_height,
            );
            lines.push(build_vision_line(
                &candidate,
                candidate.string().to_string(),
                rect,
                frame_width,
                frame_height,
            ));
        }
    }
    lines.sort_by_key(|line| (line.rect.origin.y, line.rect.origin.x));
    Ok(lines)
}

pub(super) fn recognize_text(
    frame: Arc<RgbaFrame>,
) -> Result<(Vec<OcrLine>, Arc<RgbaFrame>), OcrError> {
    let lines = recognize_via_worker(&frame)?;
    Ok((lines, frame))
}

fn normalized_rect(
    origin_x: f64,
    origin_y: f64,
    width: f64,
    height: f64,
    frame_width: f64,
    frame_height: f64,
) -> PhysicalRect {
    let left = origin_x * frame_width;
    let top = (1.0 - origin_y - height) * frame_height;
    PhysicalRect::new(
        left.round() as i32,
        top.round() as i32,
        (width * frame_width).round().max(1.0) as u32,
        (height * frame_height).round().max(1.0) as u32,
    )
}

fn build_vision_line(
    candidate: &VNRecognizedText,
    text: String,
    rect: PhysicalRect,
    frame_width: f64,
    frame_height: f64,
) -> OcrLine {
    let text = text.trim_end();
    if text.is_empty() || text.chars().count() > MAX_VISION_CHARS {
        return build_line(text.to_owned(), rect);
    }
    let mut chars = Vec::with_capacity(text.chars().count());
    let mut location = 0_usize;
    for ch in text.chars() {
        let range = NSRange::new(location, ch.len_utf16());
        location += ch.len_utf16();
        // SAFETY: the range covers one character of the candidate string.
        let Ok(observation) = (unsafe { candidate.boundingBoxForRange_error(range) }) else {
            return build_line(text.to_owned(), rect);
        };
        // SAFETY: the observation is a live result returned by Vision.
        let bounds = unsafe { observation.boundingBox() };
        let char_rect = normalized_rect(
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
            frame_width,
            frame_height,
        );
        chars.push(OcrChar {
            ch,
            rect: char_rect,
        });
    }
    if !vision_chars_are_usable(&chars, rect) {
        return build_line(text.to_owned(), rect);
    }
    OcrLine {
        text: text.to_owned(),
        rect,
        chars,
    }
}

fn vision_chars_are_usable(chars: &[OcrChar], line: PhysicalRect) -> bool {
    let visible: Vec<&OcrChar> = chars
        .iter()
        .filter(|item| !item.ch.is_whitespace())
        .collect();
    if visible.len() <= 1 {
        return true;
    }
    let min_x = visible
        .iter()
        .map(|item| item.rect.origin.x)
        .min()
        .unwrap_or(0);
    let max_x = visible
        .iter()
        .map(|item| item.rect.origin.x + item.rect.size.width as i32)
        .max()
        .unwrap_or(0);
    if max_x <= min_x {
        return false;
    }
    let line_width = line.size.width.max(1) as f32;
    let widest = visible
        .iter()
        .map(|item| item.rect.size.width as f32)
        .fold(0.0_f32, f32::max);
    widest <= line_width * 0.9
}

const WORKER_MAGIC: u32 = 0x434F_4350;
const WORKER_IDLE_TIMEOUT: Duration = Duration::from_secs(20);
const WORKER_REAP_INTERVAL: Duration = Duration::from_secs(5);
const MAX_WORKER_IMAGE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_WORKER_TEXT_BYTES: u32 = 4 * 1024 * 1024;
const MAX_WORKER_ERROR_BYTES: u32 = 64 * 1024;

struct VisionWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
    last_used: Instant,
}

impl VisionWorker {
    fn spawn() -> std::io::Result<Self> {
        let mut child = Command::new(std::env::current_exe()?)
            .arg(crate::VISION_WORKER_ARG)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::BrokenPipe, "missing OCR worker stdin")
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::BrokenPipe, "missing OCR worker stdout")
        })?;
        Ok(Self {
            child,
            stdin,
            stdout,
            last_used: Instant::now(),
        })
    }

    fn recognize(&mut self, frame: &RgbaFrame) -> std::io::Result<Result<Vec<OcrLine>, String>> {
        write_request(&mut self.stdin, frame)?;
        let response = read_response(&mut self.stdout)?;
        self.last_used = Instant::now();
        Ok(response)
    }
}

impl Drop for VisionWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct WorkerSlot {
    worker: Option<VisionWorker>,
    reaper: bool,
}

static WORKER_SLOT: OnceLock<Mutex<WorkerSlot>> = OnceLock::new();

fn worker_slot() -> &'static Mutex<WorkerSlot> {
    WORKER_SLOT.get_or_init(|| {
        Mutex::new(WorkerSlot {
            worker: None,
            reaper: false,
        })
    })
}

fn ensure_reaper(slot: &'static Mutex<WorkerSlot>) {
    let mut guard = slot.lock().unwrap_or_else(|poison| poison.into_inner());
    if guard.reaper {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("capin-ocr-vision-reaper".to_owned())
        .spawn(move || {
            loop {
                std::thread::sleep(WORKER_REAP_INTERVAL);
                let worker = {
                    let mut guard = slot.lock().unwrap_or_else(|poison| poison.into_inner());
                    let expired = guard
                        .worker
                        .as_ref()
                        .is_some_and(|worker| worker.last_used.elapsed() >= WORKER_IDLE_TIMEOUT);
                    if expired { guard.worker.take() } else { None }
                };
                drop(worker);
            }
        })
        .is_ok();
    guard.reaper = spawned;
}

fn recognize_via_worker(frame: &RgbaFrame) -> Result<Vec<OcrLine>, OcrError> {
    let slot = worker_slot();
    ensure_reaper(slot);
    let mut guard = slot.lock().unwrap_or_else(|poison| poison.into_inner());
    for _ in 0..2 {
        if guard.worker.is_none() {
            let worker = VisionWorker::spawn().map_err(|error| {
                OcrError::Platform(format!("failed to start the OCR worker: {error}"))
            })?;
            guard.worker = Some(worker);
        }
        let outcome = match guard.worker.as_mut() {
            Some(worker) => worker.recognize(frame),
            None => continue,
        };
        match outcome {
            Ok(Ok(lines)) => return Ok(lines),
            Ok(Err(error)) => return Err(OcrError::Platform(error)),
            Err(_) => guard.worker = None,
        }
    }
    Err(OcrError::Platform(
        "the OCR worker stopped unexpectedly".to_owned(),
    ))
}

pub(crate) fn run_worker() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    while let Ok(Some(frame)) = read_request(&mut reader) {
        let result = recognize_in_process(&frame).map_err(|error| error.to_string());
        if write_response(&mut writer, &result).is_err() {
            break;
        }
    }
}

fn read_u32(reader: &mut impl Read) -> std::io::Result<u32> {
    let mut bytes = [0u8; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_i32(reader: &mut impl Read) -> std::io::Result<i32> {
    let mut bytes = [0u8; 4];
    reader.read_exact(&mut bytes)?;
    Ok(i32::from_le_bytes(bytes))
}

fn read_u64(reader: &mut impl Read) -> std::io::Result<u64> {
    let mut bytes = [0u8; 8];
    reader.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn write_rect(writer: &mut impl Write, rect: &PhysicalRect) -> std::io::Result<()> {
    writer.write_all(&rect.origin.x.to_le_bytes())?;
    writer.write_all(&rect.origin.y.to_le_bytes())?;
    writer.write_all(&rect.size.width.to_le_bytes())?;
    writer.write_all(&rect.size.height.to_le_bytes())
}

fn read_rect(reader: &mut impl Read) -> std::io::Result<PhysicalRect> {
    let x = read_i32(reader)?;
    let y = read_i32(reader)?;
    let width = read_u32(reader)?;
    let height = read_u32(reader)?;
    Ok(PhysicalRect::new(x, y, width, height))
}

fn write_bytes(writer: &mut impl Write, bytes: &[u8]) -> std::io::Result<()> {
    let length = u32::try_from(bytes.len()).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "OCR payload too large")
    })?;
    writer.write_all(&length.to_le_bytes())?;
    writer.write_all(bytes)
}

fn read_bytes(reader: &mut impl Read, limit: u32) -> std::io::Result<Vec<u8>> {
    let length = read_u32(reader)?;
    if length > limit {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "OCR payload too large",
        ));
    }
    let mut bytes = vec![0u8; length as usize];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn write_request(writer: &mut impl Write, frame: &RgbaFrame) -> std::io::Result<()> {
    let packed = frame.packed_pixels();
    writer.write_all(&WORKER_MAGIC.to_le_bytes())?;
    writer.write_all(&frame.width().to_le_bytes())?;
    writer.write_all(&frame.height().to_le_bytes())?;
    writer.write_all(&(packed.len() as u64).to_le_bytes())?;
    writer.write_all(packed.as_ref())?;
    writer.flush()
}

fn read_request(reader: &mut impl Read) -> std::io::Result<Option<RgbaFrame>> {
    let mut magic = [0u8; 4];
    match reader.read_exact(&mut magic) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    if u32::from_le_bytes(magic) != WORKER_MAGIC {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "unexpected OCR worker request",
        ));
    }
    let width = read_u32(reader)?;
    let height = read_u32(reader)?;
    let length = read_u64(reader)?;
    let expected = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4));
    if length > MAX_WORKER_IMAGE_BYTES || expected != Some(length) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid OCR worker image size",
        ));
    }
    let mut pixels = vec![0u8; length as usize];
    reader.read_exact(&mut pixels)?;
    RgbaFrame::from_pixels(width, height, pixels)
        .map(Some)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error.to_string()))
}

fn write_response(
    writer: &mut impl Write,
    result: &Result<Vec<OcrLine>, String>,
) -> std::io::Result<()> {
    match result {
        Ok(lines) => {
            writer.write_all(&[0u8])?;
            let line_count = u32::try_from(lines.len()).map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "too many OCR lines")
            })?;
            writer.write_all(&line_count.to_le_bytes())?;
            for line in lines {
                write_rect(writer, &line.rect)?;
                write_bytes(writer, line.text.as_bytes())?;
                let char_count = u32::try_from(line.chars.len()).map_err(|_| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, "too many OCR chars")
                })?;
                writer.write_all(&char_count.to_le_bytes())?;
                for item in &line.chars {
                    writer.write_all(&(item.ch as u32).to_le_bytes())?;
                    write_rect(writer, &item.rect)?;
                }
            }
        }
        Err(error) => {
            writer.write_all(&[1u8])?;
            write_bytes(writer, error.as_bytes())?;
        }
    }
    writer.flush()
}

fn read_response(reader: &mut impl Read) -> std::io::Result<Result<Vec<OcrLine>, String>> {
    let mut tag = [0u8; 1];
    reader.read_exact(&mut tag)?;
    if tag[0] == 1 {
        let bytes = read_bytes(reader, MAX_WORKER_ERROR_BYTES)?;
        let error = String::from_utf8(bytes).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid OCR worker error")
        })?;
        return Ok(Err(error));
    }
    if tag[0] != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "invalid OCR worker response",
        ));
    }
    let line_count = read_u32(reader)?;
    let mut lines = Vec::with_capacity(line_count.min(4096) as usize);
    for _ in 0..line_count {
        let rect = read_rect(reader)?;
        let text = read_bytes(reader, MAX_WORKER_TEXT_BYTES)?;
        let text = String::from_utf8(text).map_err(|_| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid OCR worker text")
        })?;
        let char_count = read_u32(reader)?;
        let mut chars = Vec::with_capacity(char_count.min(65_536) as usize);
        for _ in 0..char_count {
            let code = read_u32(reader)?;
            let ch = char::from_u32(code).ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "invalid OCR worker character",
                )
            })?;
            let rect = read_rect(reader)?;
            chars.push(OcrChar { ch, rect });
        }
        lines.push(OcrLine { text, rect, chars });
    }
    Ok(Ok(lines))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn worker_request_round_trip_preserves_the_frame() {
        let frame = RgbaFrame::from_pixels(3, 2, (0..24).collect()).unwrap();
        let mut bytes = Vec::new();
        write_request(&mut bytes, &frame).unwrap();
        let mut reader = Cursor::new(bytes);
        let decoded = read_request(&mut reader).unwrap().unwrap();
        assert_eq!(decoded.pixels(), frame.pixels());
        assert!(read_request(&mut reader).unwrap().is_none());
    }

    #[test]
    fn worker_response_round_trip_preserves_lines_and_chars() {
        let lines = vec![OcrLine {
            text: "ab".to_owned(),
            rect: PhysicalRect::new(1, 2, 30, 12),
            chars: vec![
                OcrChar {
                    ch: 'a',
                    rect: PhysicalRect::new(1, 2, 10, 12),
                },
                OcrChar {
                    ch: 'b',
                    rect: PhysicalRect::new(11, 2, 10, 12),
                },
            ],
        }];
        let mut bytes = Vec::new();
        write_response(&mut bytes, &Ok(lines.clone())).unwrap();
        let decoded = read_response(&mut Cursor::new(bytes)).unwrap().unwrap();
        assert_eq!(decoded, lines);

        let mut error_bytes = Vec::new();
        write_response(&mut error_bytes, &Err("failed".to_owned())).unwrap();
        assert_eq!(
            read_response(&mut Cursor::new(error_bytes)).unwrap(),
            Err("failed".to_owned())
        );
    }
}
