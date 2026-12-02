use std::sync::Arc;

use core_types::{PhysicalRect, RgbaFrame};
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrChar {
    pub ch: char,
    pub rect: PhysicalRect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrLine {
    pub text: String,
    pub rect: PhysicalRect,
    pub chars: Vec<OcrChar>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OcrOutput {
    pub text: String,
    pub lines: Vec<OcrLine>,
    pub table: Option<OcrTable>,
    pub codes: Vec<OcrCode>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrCode {
    pub content: String,
    pub rect: PhysicalRect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OcrOptions {
    pub text: bool,
    pub qr: bool,
}

impl Default for OcrOptions {
    fn default() -> Self {
        Self {
            text: true,
            qr: true,
        }
    }
}

#[derive(Debug, Error)]
pub enum OcrError {
    #[error("text recognition is unavailable on this platform")]
    Unsupported,
    #[error("{0}")]
    Platform(String),
}

mod table;
pub use table::{OcrTable, OcrTableCell};

#[cfg(target_os = "macos")]
mod macos_impl;
#[cfg(any(target_os = "windows", test))]
mod tiling;
#[cfg(target_os = "windows")]
mod windows_impl;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod unsupported {
    use std::sync::Arc;

    use core_types::RgbaFrame;

    use crate::OcrError;

    pub(super) fn recognize_text(
        _frame: Arc<RgbaFrame>,
    ) -> Result<(Vec<crate::OcrLine>, Arc<RgbaFrame>), OcrError> {
        Err(OcrError::Unsupported)
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use unsupported as platform;

#[cfg(target_os = "macos")]
use macos_impl as platform;
#[cfg(target_os = "windows")]
use windows_impl as platform;

pub fn release_idle_engine() -> bool {
    #[cfg(all(
        target_os = "windows",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    {
        windows_impl::release_engine()
    }
    #[cfg(not(all(
        target_os = "windows",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    {
        false
    }
}

pub fn recognize(frame: RgbaFrame) -> OcrOutput {
    recognize_with(frame, OcrOptions::default())
}

pub fn recognize_with(frame: RgbaFrame, options: OcrOptions) -> OcrOutput {
    recognize_shared(Arc::new(frame), options)
}

pub fn recognize_shared(frame: Arc<RgbaFrame>, options: OcrOptions) -> OcrOutput {
    let codes = if options.qr {
        decode_codes(&frame)
    } else {
        Vec::new()
    };
    if !options.text {
        return OcrOutput {
            codes,
            ..Default::default()
        };
    }
    match platform::recognize_text(frame) {
        Ok((mut lines, frame)) => {
            lines.retain(|line| !is_decorative_noise(&line.text));
            for line in &mut lines {
                normalize_latin_punctuation(line);
            }
            let text = join_ocr_lines(&lines);
            let table = detect_table(&lines, &frame);
            OcrOutput {
                text,
                lines,
                table,
                codes,
                error: None,
            }
        }
        Err(error) => OcrOutput {
            text: String::new(),
            lines: Vec::new(),
            table: None,
            codes,
            error: Some(error.to_string()),
        },
    }
}

use table::detect_table;

fn normalize_latin_punctuation(line: &mut OcrLine) {
    let chars: Vec<char> = line.text.chars().collect();
    let meaningful: Vec<char> = chars
        .iter()
        .copied()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    if meaningful.is_empty() {
        return;
    }
    if !meaningful.iter().any(|ch| is_cjk(*ch)) {
        line.text = line.text.chars().map(normalize_latin_char).collect();
        for item in &mut line.chars {
            item.ch = normalize_latin_char(item.ch);
        }
        return;
    }
    let ascii = meaningful
        .iter()
        .filter(|ch| ch.is_ascii_alphanumeric() || ch.is_ascii_punctuation())
        .count();
    if ascii * 3 < meaningful.len() * 2 {
        return;
    }
    let normalized: Vec<char> = chars
        .iter()
        .enumerate()
        .map(|(index, &ch)| {
            let previous = chars[..index]
                .iter()
                .rev()
                .copied()
                .find(|ch| !ch.is_whitespace());
            let next = chars[index + 1..]
                .iter()
                .copied()
                .find(|ch| !ch.is_whitespace());
            normalize_mixed_char(ch, previous, next)
        })
        .collect();
    line.text = normalized.iter().collect();
    if line.chars.len() == normalized.len() {
        for (item, ch) in line.chars.iter_mut().zip(normalized) {
            item.ch = ch;
        }
    }
}

fn normalize_latin_char(ch: char) -> char {
    let code = ch as u32;
    if (0xFF01..=0xFF5E).contains(&code) {
        return char::from_u32(code - 0xFEE0).unwrap_or(ch);
    }
    match ch {
        '\u{3000}' => ' ',
        '\u{3002}' => '.',
        '\u{3001}' => ',',
        _ => ch,
    }
}

fn normalize_mixed_char(ch: char, previous: Option<char>, next: Option<char>) -> char {
    let previous_ascii = previous.is_some_and(|ch| ch.is_ascii_alphanumeric());
    let next_ascii = next.is_some_and(|ch| ch.is_ascii_alphanumeric());
    if !previous_ascii && !next_ascii {
        return ch;
    }
    match ch {
        '\u{FF0C}' | '\u{3001}' => {
            return if previous.is_some_and(|ch| ch.is_ascii_digit())
                && next.is_some_and(|ch| ch.is_ascii_digit())
            {
                '.'
            } else {
                ','
            };
        }
        '\u{3002}' => return '.',
        '\u{4E00}' => return '_',
        '\u{2014}' | '\u{2013}' | '\u{2015}' => return '-',
        _ => {}
    }
    let code = ch as u32;
    if (0xFF01..=0xFF5E).contains(&code) {
        return char::from_u32(code - 0xFEE0).unwrap_or(ch);
    }
    ch
}

#[allow(dead_code)]
pub(crate) fn merge_recognition_overlap(previous: &str, next: &str) -> String {
    let mut merged = String::with_capacity(previous.len() + next.len());
    merged.push_str(previous);
    let max_overlap = previous.chars().count().min(next.chars().count()).min(8);
    let overlap = (1..=max_overlap)
        .rev()
        .find(|&count| previous.ends_with(prefix_chars(next, count)))
        .unwrap_or(0);
    merged.extend(next.chars().skip(overlap));
    merged
}

fn prefix_chars(text: &str, count: usize) -> &str {
    let byte = text
        .char_indices()
        .nth(count)
        .map_or(text.len(), |(index, _)| index);
    &text[..byte]
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3040..=0x30FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
    )
}

fn is_decorative_noise(text: &str) -> bool {
    let meaningful: Vec<char> = text.chars().filter(|ch| !ch.is_whitespace()).collect();
    if meaningful.is_empty() {
        return false;
    }
    if meaningful
        .iter()
        .all(|ch| matches!(*ch as u32, 0x2500..=0x259F))
    {
        return true;
    }
    if meaningful.len() == 1 && matches!(meaningful[0] as u32, 0x25A0..=0x25FF) {
        return true;
    }
    false
}

fn identify_tabular_lines(lines: &[OcrLine]) -> Vec<bool> {
    let n = lines.len();
    let mut tabular = vec![false; n];
    if n < 3 {
        return tabular;
    }
    let heights: Vec<f32> = lines.iter().map(|l| l.rect.size.height as f32).collect();
    let lefts: Vec<f32> = lines.iter().map(|l| l.rect.origin.x as f32).collect();
    let gaps: Vec<f32> = (0..n - 1)
        .map(|i| {
            let prev_bottom = lines[i].rect.origin.y as f32 + lines[i].rect.size.height as f32;
            (lines[i + 1].rect.origin.y as f32 - prev_bottom).max(0.0)
        })
        .collect();

    let mut i = 0;
    while i < n - 2 {
        let h = heights[i];
        if h <= 0.0 {
            i += 1;
            continue;
        }
        if !is_record_line(&lines[i].text)
            || !is_record_line(&lines[i + 1].text)
            || !is_record_line(&lines[i + 2].text)
        {
            i += 1;
            continue;
        }
        if gaps[i] > h * 0.35 || gaps[i + 1] > h * 0.35 {
            i += 1;
            continue;
        }
        if (heights[i + 1] - h).abs() > h * 0.2 || (heights[i + 2] - h).abs() > h * 0.2 {
            i += 1;
            continue;
        }
        if (lefts[i + 1] - lefts[i]).abs() > h * 0.5 || (lefts[i + 2] - lefts[i]).abs() > h * 0.5 {
            i += 1;
            continue;
        }
        let mut end = i + 3;
        while end < n {
            if gaps[end - 1] > h * 0.35 {
                break;
            }
            if (heights[end] - h).abs() > h * 0.2 {
                break;
            }
            if (lefts[end] - lefts[i]).abs() > h * 0.5 {
                break;
            }
            if !is_record_line(&lines[end].text) {
                break;
            }
            end += 1;
        }
        for item in tabular.iter_mut().take(end).skip(i) {
            *item = true;
        }
        i = end;
    }
    tabular
}

fn is_record_line(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.starts_with(|ch: char| ch.is_ascii_digit()) {
        return true;
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if tokens.len() < 3 {
        return false;
    }
    let numeric = tokens
        .iter()
        .filter(|t| t.chars().any(|ch| ch.is_ascii_digit()))
        .count();
    numeric >= 2
}

pub fn join_ocr_lines(lines: &[OcrLine]) -> String {
    let Some((first, rest)) = lines.split_first() else {
        return String::new();
    };
    let tabular = identify_tabular_lines(lines);
    let max_right = lines
        .iter()
        .map(|line| line.rect.origin.x + line.rect.size.width as i32)
        .max()
        .unwrap_or(0);
    let mut text = first.text.clone();
    let mut previous = first;
    for (index, next) in rest.iter().enumerate() {
        let separator = if tabular[index] && tabular[index + 1] {
            "\n"
        } else {
            line_join_separator(previous, next, max_right)
        };
        if separator == " "
            && text.ends_with('-')
            && next
                .text
                .chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_lowercase())
        {
            text.pop();
        } else {
            text.push_str(separator);
        }
        text.push_str(&next.text);
        previous = next;
    }
    text
}

pub fn line_join_separator(previous: &OcrLine, next: &OcrLine, block_right: i32) -> &'static str {
    let previous_text = previous.text.trim_end();
    let next_text = next.text.trim_start();
    if previous_text.is_empty() || next_text.is_empty() {
        return "\n";
    }
    let height = previous.rect.size.height.max(next.rect.size.height).max(1) as f32;
    let gap = next.rect.origin.y as f32
        - (previous.rect.origin.y + previous.rect.size.height as i32) as f32;
    let previous_right = previous.rect.origin.x + previous.rect.size.width as i32;
    let indent = next.rect.origin.x - previous.rect.origin.x;

    if gap > height * 0.6
        || ends_sentence(previous_text)
        || starts_list_item(next_text)
        || indent as f32 > height * 0.8
        || (previous_right as f32) < block_right as f32 - height * 2.0
    {
        return "\n";
    }

    let last = previous_text.chars().next_back();
    let first = next_text.chars().next();
    match (last, first) {
        (Some(last), Some(first)) if last.is_ascii() && first.is_ascii() => {
            if !needs_join_space(last, first) {
                ""
            } else {
                " "
            }
        }
        _ => "",
    }
}

fn ends_sentence(text: &str) -> bool {
    let mut chars = text.chars().rev();
    let Some(last) = chars.next() else {
        return false;
    };
    if is_sentence_end(last) {
        return true;
    }
    if matches!(
        last,
        '"' | '\'' | ')' | ']' | '}' | '\u{201D}' | '\u{2019}' | '\u{FF09}' | '\u{3011}'
    ) {
        return chars.next().is_some_and(is_sentence_end);
    }
    false
}

fn is_sentence_end(ch: char) -> bool {
    matches!(
        ch,
        '.' | '!' | '?' | '\u{2026}' | '\u{3002}' | '\u{FF01}' | '\u{FF1F}'
    )
}

fn starts_list_item(text: &str) -> bool {
    let text = text.trim_start();
    let Some(first) = text.chars().next() else {
        return false;
    };
    if matches!(first, '•' | '·' | '●' | '○' | '▪' | '▫' | '*' | '–' | '—') {
        return true;
    }
    if first.is_ascii_digit() {
        let mut rest = text.chars().skip_while(|ch| ch.is_ascii_digit());
        return matches!(rest.next(), Some('.' | ')' | '\u{3001}' | '\u{FF09}'));
    }
    first == '-' && text.chars().nth(1).is_some_and(char::is_whitespace)
}

fn needs_join_space(previous: char, next: char) -> bool {
    if !previous.is_ascii() || !next.is_ascii() {
        return false;
    }
    if matches!(previous, '(' | '[' | '{' | '"' | '\'') {
        return false;
    }
    !matches!(
        next,
        ')' | ']' | '}' | ',' | '.' | ';' | ':' | '?' | '!' | '%' | '"' | '\''
    )
}

#[allow(dead_code)]
pub(crate) fn build_line(text: String, rect: PhysicalRect) -> OcrLine {
    let text = text.trim_end().to_owned();
    let chars = layout_chars(&text, rect);
    OcrLine { text, rect, chars }
}

#[allow(dead_code)]
pub(crate) fn build_line_from_words(words: &[(String, PhysicalRect)]) -> Option<OcrLine> {
    let words: Vec<(&str, PhysicalRect)> = words
        .iter()
        .filter_map(|(text, rect)| {
            let text = text.trim();
            (!text.is_empty() && rect.size.width > 0).then_some((text, *rect))
        })
        .collect();
    if words.is_empty() {
        return None;
    }

    let mut text = String::new();
    let mut chars: Vec<OcrChar> = Vec::new();
    let mut line: Option<PhysicalRect> = None;
    let mut previous: Option<PhysicalRect> = None;
    let mut previous_char: Option<char> = None;
    for (word, rect) in &words {
        if let (Some(prev_char), Some(prev_rect), Some(first)) =
            (previous_char, previous, word.chars().next())
            && needs_space(prev_char, first)
        {
            let left = prev_rect.origin.x + prev_rect.size.width as i32;
            let width = (rect.origin.x - left).max(1) as u32;
            chars.push(OcrChar {
                ch: ' ',
                rect: PhysicalRect::new(left, rect.origin.y, width, rect.size.height),
            });
            text.push(' ');
        }
        let mut word_chars = layout_chars(word, *rect);
        text.push_str(word);
        chars.append(&mut word_chars);
        line = Some(match line {
            Some(current) => union_rect(current, *rect),
            None => *rect,
        });
        previous = Some(*rect);
        previous_char = word.chars().last();
    }

    Some(OcrLine {
        text: text.trim_end().to_owned(),
        rect: line?,
        chars,
    })
}

#[allow(dead_code)]
fn needs_space(previous: char, next: char) -> bool {
    if previous.is_ascii_digit() && next.is_ascii_digit() {
        return false;
    }
    let latin = |ch: char| ch.is_ascii_alphanumeric() || ch.is_ascii_punctuation();
    if !latin(previous) || !latin(next) {
        return false;
    }
    if matches!(previous, '(' | '[' | '{' | '"' | '\'') {
        return false;
    }
    !matches!(
        next,
        ')' | ']' | '}' | ',' | '.' | ';' | ':' | '?' | '!' | '%' | '"' | '\''
    )
}

#[allow(dead_code)]
fn union_rect(a: PhysicalRect, b: PhysicalRect) -> PhysicalRect {
    let left = a.origin.x.min(b.origin.x);
    let top = a.origin.y.min(b.origin.y);
    let right = (a.origin.x + a.size.width as i32).max(b.origin.x + b.size.width as i32);
    let bottom = (a.origin.y + a.size.height as i32).max(b.origin.y + b.size.height as i32);
    PhysicalRect::new(left, top, (right - left) as u32, (bottom - top) as u32)
}

#[allow(dead_code)]
fn layout_chars(text: &str, rect: PhysicalRect) -> Vec<OcrChar> {
    if text.is_empty() || rect.size.width == 0 {
        return Vec::new();
    }
    let weights: Vec<f32> = text.chars().map(char_weight).collect();
    let total: f32 = weights.iter().sum::<f32>().max(0.1);
    let mut x = rect.origin.x as f32;
    let mut chars = Vec::with_capacity(weights.len());
    for (index, (ch, weight)) in text.chars().zip(weights.iter()).enumerate() {
        let last = index + 1 == weights.len();
        let width = if last {
            (rect.origin.x as f32 + rect.size.width as f32 - x).max(1.0)
        } else {
            (rect.size.width as f32 * weight / total).max(1.0)
        };
        chars.push(OcrChar {
            ch,
            rect: PhysicalRect::new(
                x.round() as i32,
                rect.origin.y,
                width.round().max(1.0) as u32,
                rect.size.height,
            ),
        });
        x += width;
    }
    chars
}

#[allow(dead_code)]
fn char_weight(ch: char) -> f32 {
    if ch.is_whitespace() {
        0.5
    } else if ch.is_ascii_punctuation() {
        0.55
    } else if ch.is_ascii() {
        0.8
    } else {
        1.2
    }
}

const QR_MAX_EDGE: u32 = 2048;
const BARCODE_MAX_PIXELS: u64 = 16_000_000;
const BARCODE_MAX_EXTENT: u32 = 512;
const BARCODE_MIN_TRANSITIONS: u32 = 8;

const BARCODE_FORMATS: [rxing::BarcodeFormat; 9] = [
    rxing::BarcodeFormat::EAN_13,
    rxing::BarcodeFormat::EAN_8,
    rxing::BarcodeFormat::UPC_A,
    rxing::BarcodeFormat::UPC_E,
    rxing::BarcodeFormat::CODE_39,
    rxing::BarcodeFormat::CODE_93,
    rxing::BarcodeFormat::CODE_128,
    rxing::BarcodeFormat::ITF,
    rxing::BarcodeFormat::CODABAR,
];

fn decode_codes(frame: &RgbaFrame) -> Vec<OcrCode> {
    let gray = gray_image(frame);
    let mut codes = decode_qr(&gray);
    if codes.is_empty()
        && let Some(code) = decode_barcode(&gray)
    {
        codes.push(code);
    }
    codes
}

fn gray_image(frame: &RgbaFrame) -> image::GrayImage {
    let mut gray = image::GrayImage::new(frame.width(), frame.height());
    let packed = frame.packed_pixels();
    for (target, source) in gray.pixels_mut().zip(packed.as_ref().as_chunks::<4>().0) {
        *target = image::Luma([core_types::luma8(source[0], source[1], source[2])]);
    }
    gray
}

fn decode_qr(gray: &image::GrayImage) -> Vec<OcrCode> {
    let long_edge = gray.width().max(gray.height());
    let scan = if long_edge > QR_MAX_EDGE {
        let scale = QR_MAX_EDGE as f32 / long_edge as f32;
        image::imageops::resize(
            gray,
            ((gray.width() as f32 * scale).round() as u32).max(1),
            ((gray.height() as f32 * scale).round() as u32).max(1),
            image::imageops::FilterType::Triangle,
        )
    } else {
        gray.clone()
    };

    let scan_width = scan.width();
    let scan_height = scan.height();
    let mut prepared = rqrr::PreparedImage::prepare(scan);
    let mut codes: Vec<OcrCode> = Vec::new();
    for grid in prepared.detect_grids() {
        if let Ok((_, content)) = grid.decode()
            && !content.is_empty()
            && !codes.iter().any(|code| code.content == content)
        {
            codes.push(OcrCode {
                content,
                rect: qr_rect(
                    grid.bounds,
                    scan_width,
                    scan_height,
                    gray.width(),
                    gray.height(),
                ),
            });
        }
    }
    codes
}

fn decode_barcode(gray: &image::GrayImage) -> Option<OcrCode> {
    let pixels = u64::from(gray.width()) * u64::from(gray.height());
    let scan = if pixels > BARCODE_MAX_PIXELS {
        let scale = (BARCODE_MAX_PIXELS as f64 / pixels as f64).sqrt();
        std::borrow::Cow::Owned(image::imageops::resize(
            gray,
            ((gray.width() as f64 * scale).round() as u32).max(1),
            ((gray.height() as f64 * scale).round() as u32).max(1),
            image::imageops::FilterType::Triangle,
        ))
    } else {
        std::borrow::Cow::Borrowed(gray)
    };

    let (content, points) = scan_barcode_rows(scan.as_ref())?;
    if content.is_empty() {
        return None;
    }
    let rect = barcode_rect(scan.as_ref(), &points)?;
    Some(OcrCode {
        content,
        rect: scale_rect(
            rect,
            gray.width() as f32 / scan.width() as f32,
            gray.height() as f32 / scan.height() as f32,
            gray.width(),
            gray.height(),
        ),
    })
}

fn scan_barcode_rows(gray: &image::GrayImage) -> Option<(String, Vec<rxing::Point>)> {
    use rxing::oned::{MultiFormatOneDReader, OneDReader};

    let width = gray.width();
    let height = gray.height();
    if width == 0 || height == 0 {
        return None;
    }
    let hints = rxing::DecodeHints {
        PossibleFormats: Some(BARCODE_FORMATS.into_iter().collect()),
        ..Default::default()
    };
    let mut reader = MultiFormatOneDReader::new(&hints);
    let source = rxing::Luma8Source::new_with_slice(gray.as_raw(), width, height).ok()?;
    let bitmap = rxing::BinaryBitmap::new(rxing::common::HybridBinarizer::new(source));
    let stride = width as usize;
    let data = gray.as_raw();
    let step = (height / 360).max(2);
    for y in (0..height).step_by(step as usize) {
        let start = y as usize * stride;
        if transitions(&data[start..start + stride])
            .is_none_or(|count| count < BARCODE_MIN_TRANSITIONS)
        {
            continue;
        }
        let Ok(mut row) = bitmap.get_black_row(y as usize) else {
            continue;
        };
        if let Ok(result) = reader.decode_row(y, &row, &hints) {
            return Some(barcode_hit(result, y, width, false));
        }
        row.to_mut().reverse();
        if let Ok(result) = reader.decode_row(y, &row, &hints) {
            return Some(barcode_hit(result, y, width, true));
        }
    }
    None
}

fn barcode_hit(
    result: rxing::RXingResult,
    row: u32,
    width: u32,
    reversed: bool,
) -> (String, Vec<rxing::Point>) {
    let points = result
        .getPoints()
        .iter()
        .map(|point| {
            let x = if reversed {
                width as f32 - point.x - 1.0
            } else {
                point.x
            };
            rxing::Point {
                x: x.clamp(0.0, width as f32 - 1.0),
                y: row as f32,
            }
        })
        .collect();
    (result.getText().trim().to_owned(), points)
}

fn scale_rect(
    rect: PhysicalRect,
    scale_x: f32,
    scale_y: f32,
    width: u32,
    height: u32,
) -> PhysicalRect {
    let to_x = |value: i32| ((value as f32) * scale_x).round().clamp(0.0, width as f32) as i32;
    let to_y = |value: i32| ((value as f32) * scale_y).round().clamp(0.0, height as f32) as i32;
    let left = to_x(rect.origin.x);
    let top = to_y(rect.origin.y);
    let right = to_x(rect.origin.x + rect.size.width as i32);
    let bottom = to_y(rect.origin.y + rect.size.height as i32);
    PhysicalRect::new(
        left,
        top,
        (right - left).max(1) as u32,
        (bottom - top).max(1) as u32,
    )
}

fn barcode_rect(gray: &image::GrayImage, points: &[rxing::Point]) -> Option<PhysicalRect> {
    let width = gray.width();
    let height = gray.height();
    if width == 0 || height == 0 {
        return None;
    }
    let mut left = f32::MAX;
    let mut top = f32::MAX;
    let mut right = f32::MIN;
    let mut bottom = f32::MIN;
    for point in points {
        if !point.x.is_finite() || !point.y.is_finite() {
            continue;
        }
        left = left.min(point.x);
        top = top.min(point.y);
        right = right.max(point.x);
        bottom = bottom.max(point.y);
    }
    if left == f32::MAX || right - left < 1.0 {
        return None;
    }
    let x_start = left.max(0.0).floor() as u32;
    let x_end = (right.min(width as f32).ceil() as u32).min(width);
    if x_end <= x_start + 1 {
        return None;
    }
    let center = (((top + bottom) / 2.0).round() as u32).min(height - 1);
    let (band_top, band_bottom) = horizontal_extent(gray, center, x_start, x_end)
        .unwrap_or_else(|| fallback_extent(center, (x_end - x_start) as f32, height));
    Some(PhysicalRect::new(
        x_start as i32,
        band_top as i32,
        x_end - x_start,
        band_bottom - band_top + 1,
    ))
}

fn horizontal_extent(
    gray: &image::GrayImage,
    center: u32,
    x_start: u32,
    x_end: u32,
) -> Option<(u32, u32)> {
    let reference = row_transitions(gray, center, x_start, x_end)?;
    if reference < BARCODE_MIN_TRANSITIONS {
        return None;
    }
    let minimum = (reference / 3).max(4);
    let mut top = center;
    let mut bottom = center;
    while top > 0 && center - top < BARCODE_MAX_EXTENT {
        match row_transitions(gray, top - 1, x_start, x_end) {
            Some(count) if count >= minimum => top -= 1,
            _ => break,
        }
    }
    while bottom + 1 < gray.height() && bottom - center < BARCODE_MAX_EXTENT {
        match row_transitions(gray, bottom + 1, x_start, x_end) {
            Some(count) if count >= minimum => bottom += 1,
            _ => break,
        }
    }
    Some((top, bottom))
}

fn row_transitions(gray: &image::GrayImage, y: u32, x_start: u32, x_end: u32) -> Option<u32> {
    let stride = gray.width() as usize;
    let start = y as usize * stride + x_start as usize;
    let end = y as usize * stride + x_end as usize;
    transitions(gray.as_raw().get(start..end)?)
}

fn transitions(values: &[u8]) -> Option<u32> {
    let mut min = u8::MAX;
    let mut max = 0u8;
    for &value in values {
        min = min.min(value);
        max = max.max(value);
    }
    if max.saturating_sub(min) < 32 {
        return None;
    }
    let threshold = (u16::from(min) + u16::from(max)) / 2;
    let mut count = 0;
    let mut previous: Option<bool> = None;
    for &value in values {
        let dark = u16::from(value) < threshold;
        if previous.is_some_and(|previous| previous != dark) {
            count += 1;
        }
        previous = Some(dark);
    }
    Some(count)
}

fn fallback_extent(center: u32, length: f32, limit: u32) -> (u32, u32) {
    let half = (length * 0.12).clamp(9.0, BARCODE_MAX_EXTENT as f32 / 2.0);
    let start = (center as f32 - half).max(0.0) as u32;
    let end = ((center as f32 + half).min(limit as f32 - 1.0)).max(start as f32) as u32;
    (start, end)
}

fn qr_rect(
    bounds: [rqrr::Point; 4],
    scan_width: u32,
    scan_height: u32,
    width: u32,
    height: u32,
) -> PhysicalRect {
    let mut left = i32::MAX;
    let mut top = i32::MAX;
    let mut right = i32::MIN;
    let mut bottom = i32::MIN;
    for point in bounds {
        left = left.min(point.x);
        top = top.min(point.y);
        right = right.max(point.x);
        bottom = bottom.max(point.y);
    }
    let scale_x = width as f32 / scan_width.max(1) as f32;
    let scale_y = height as f32 / scan_height.max(1) as f32;
    let to_x = |value: i32| ((value as f32) * scale_x).round().clamp(0.0, width as f32) as i32;
    let to_y = |value: i32| ((value as f32) * scale_y).round().clamp(0.0, height as f32) as i32;
    let left = to_x(left);
    let top = to_y(top);
    let right = to_x(right);
    let bottom = to_y(bottom);
    PhysicalRect::new(
        left,
        top,
        (right - left).max(1) as u32,
        (bottom - top).max(1) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank_frame() -> RgbaFrame {
        RgbaFrame::from_pixels(32, 32, vec![255; 32 * 32 * 4]).unwrap()
    }

    #[test]
    fn character_layout_preserves_text_order() {
        let line = build_line("AΩ b".to_owned(), PhysicalRect::new(10, 20, 120, 24));
        assert_eq!(line.text, "AΩ b");
        assert_eq!(line.chars.len(), 4);
        assert_eq!(line.chars[1].ch, 'Ω');
        assert_eq!(line.chars[2].ch, ' ');
        assert!(line.chars[0].rect.origin.x >= 10);
        let last = line.chars.last().unwrap().rect;
        assert!(last.right() <= 130);
        assert!(line.chars.iter().all(|ch| ch.rect.size.height == 24));
    }

    #[test]
    fn word_layout_keeps_cjk_words_tight() {
        let line = build_line_from_words(&[
            ("\u{4f60}".to_owned(), PhysicalRect::new(10, 0, 20, 20)),
            ("\u{597d}".to_owned(), PhysicalRect::new(32, 0, 20, 20)),
            (
                "\u{4e16}\u{754c}".to_owned(),
                PhysicalRect::new(54, 0, 40, 20),
            ),
        ])
        .unwrap();
        assert_eq!(line.text, "\u{4f60}\u{597d}\u{4e16}\u{754c}");
        assert!(!line.chars.iter().any(|ch| ch.ch == ' '));
        assert_eq!(line.chars[1].rect.origin.x, 32);
    }

    #[test]
    fn word_layout_keeps_spaces_between_latin_words() {
        let line = build_line_from_words(&[
            ("Hello,".to_owned(), PhysicalRect::new(0, 0, 50, 20)),
            ("world".to_owned(), PhysicalRect::new(58, 0, 50, 20)),
        ])
        .unwrap();
        assert_eq!(line.text, "Hello, world");
        assert_eq!(line.chars.iter().filter(|ch| ch.ch == ' ').count(), 1);
    }

    #[test]
    fn latin_lines_normalize_full_width_punctuation() {
        let mut line = build_line(
            "Hello\u{FF0C}world\u{3002}".to_owned(),
            PhysicalRect::new(0, 0, 200, 20),
        );
        normalize_latin_punctuation(&mut line);
        assert_eq!(line.text, "Hello,world.");
        assert_eq!(
            line.chars.iter().map(|ch| ch.ch).collect::<String>(),
            "Hello,world."
        );

        let mut cjk = build_line(
            "\u{4F60}\u{597D}\u{FF0C}\u{4E16}\u{754C}".to_owned(),
            PhysicalRect::new(0, 0, 200, 20),
        );
        normalize_latin_punctuation(&mut cjk);
        assert_eq!(cjk.text, "\u{4F60}\u{597D}\u{FF0C}\u{4E16}\u{754C}");
    }

    #[test]
    fn mixed_latin_lines_fix_file_name_lookalikes() {
        let mut line = build_line(
            "v0\u{FF0C}1\u{FF0C}0\u{4E00}a275035_dev_setup.exe".to_owned(),
            PhysicalRect::new(0, 0, 300, 20),
        );
        normalize_latin_punctuation(&mut line);
        assert_eq!(line.text, "v0.1.0_a275035_dev_setup.exe");
        assert_eq!(
            line.chars.iter().map(|ch| ch.ch).collect::<String>(),
            "v0.1.0_a275035_dev_setup.exe"
        );
    }

    #[test]
    fn mixed_cjk_and_latin_lines_keep_real_chinese() {
        let mut line = build_line(
            "Capin\u{FF0C}\u{56FE}\u{7247}\u{5DF2}\u{4FDD}\u{5B58}".to_owned(),
            PhysicalRect::new(0, 0, 300, 20),
        );
        normalize_latin_punctuation(&mut line);
        assert_eq!(
            line.text,
            "Capin\u{FF0C}\u{56FE}\u{7247}\u{5DF2}\u{4FDD}\u{5B58}"
        );
    }

    #[test]
    fn chunk_overlap_is_not_repeated() {
        assert_eq!(merge_recognition_overlap("abc_", "_def"), "abc_def");
        assert_eq!(merge_recognition_overlap("v0.1", "1.0_a"), "v0.1.0_a");
        assert_eq!(merge_recognition_overlap("abc", "xyz"), "abcxyz");
    }

    #[test]
    fn wrapped_latin_lines_join_with_a_space() {
        let lines = vec![
            build_line(
                "The quick brown fox".to_owned(),
                PhysicalRect::new(0, 0, 190, 20),
            ),
            build_line(
                "jumps over the dog".to_owned(),
                PhysicalRect::new(0, 22, 160, 20),
            ),
        ];
        assert_eq!(
            join_ocr_lines(&lines),
            "The quick brown fox jumps over the dog"
        );
    }

    #[test]
    fn sentence_ends_and_list_markers_keep_hard_breaks() {
        let lines = vec![
            build_line(
                "First sentence.".to_owned(),
                PhysicalRect::new(0, 0, 190, 20),
            ),
            build_line(
                "Second sentence".to_owned(),
                PhysicalRect::new(0, 22, 140, 20),
            ),
            build_line(
                "\u{2022} bullet".to_owned(),
                PhysicalRect::new(0, 44, 80, 20),
            ),
        ];
        assert_eq!(
            join_ocr_lines(&lines),
            "First sentence.\nSecond sentence\n\u{2022} bullet"
        );
    }

    #[test]
    fn wrapped_cjk_lines_join_without_spaces() {
        let lines = vec![
            build_line(
                "\u{622A}\u{56FE}\u{5DE5}\u{5177}".to_owned(),
                PhysicalRect::new(0, 0, 160, 20),
            ),
            build_line(
                "\u{5E94}\u{7528}\u{7A0B}\u{5E8F}".to_owned(),
                PhysicalRect::new(0, 22, 160, 20),
            ),
        ];
        assert_eq!(
            join_ocr_lines(&lines),
            "\u{622A}\u{56FE}\u{5DE5}\u{5177}\u{5E94}\u{7528}\u{7A0B}\u{5E8F}"
        );
    }

    #[test]
    fn wrapped_hyphenation_drops_the_hyphen() {
        let lines = vec![
            build_line("inter-".to_owned(), PhysicalRect::new(0, 0, 190, 20)),
            build_line("national".to_owned(), PhysicalRect::new(0, 22, 190, 20)),
        ];
        assert_eq!(join_ocr_lines(&lines), "international");
    }

    #[test]
    fn blank_frame_has_no_codes() {
        assert!(decode_codes(&blank_frame()).is_empty());
    }

    fn render_barcode(
        content: &str,
        format: rxing::BarcodeFormat,
        mirrored: bool,
    ) -> (RgbaFrame, u32, u32) {
        use rxing::{MultiFormatWriter, Writer as _};

        let matrix = MultiFormatWriter
            .encode(content, &format, 480, 140)
            .expect("encode a barcode");
        let margin = 64u32;
        let width = matrix.width() + margin * 2;
        let height = matrix.height() + margin * 2;
        let mut pixels = vec![255u8; (width * height * 4) as usize];
        for y in 0..matrix.height() {
            for x in 0..matrix.width() {
                let source_x = if mirrored { matrix.width() - 1 - x } else { x };
                if matrix.get(source_x, y) {
                    let offset = (((y + margin) * width + (x + margin)) * 4) as usize;
                    pixels[offset..offset + 3].fill(0);
                }
            }
        }
        (
            RgbaFrame::from_pixels(width, height, pixels).unwrap(),
            margin,
            matrix.height(),
        )
    }

    #[test]
    fn code128_barcode_decodes_with_bounds() {
        let (frame, margin, matrix_height) =
            render_barcode("CAPIN-123", rxing::BarcodeFormat::CODE_128, false);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].content, "CAPIN-123");
        let rect = codes[0].rect;
        assert!(rect.origin.x >= margin as i32 - 2);
        assert!(rect.origin.y <= (margin + 4) as i32);
        assert!(rect.origin.y + rect.size.height as i32 >= (margin + matrix_height - 4) as i32);
        assert!(rect.size.height >= 20);
        assert!(rect.size.height <= matrix_height + 8);
    }

    #[test]
    fn ean13_barcode_decodes() {
        let (frame, _, _) = render_barcode("5901234123457", rxing::BarcodeFormat::EAN_13, false);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].content, "5901234123457");
    }

    #[test]
    fn upside_down_code128_barcode_decodes() {
        let (frame, _, _) = render_barcode("CAPIN-123", rxing::BarcodeFormat::CODE_128, true);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].content, "CAPIN-123");
    }

    #[test]
    fn scaled_rect_maps_back_to_original() {
        assert_eq!(
            scale_rect(PhysicalRect::new(100, 50, 200, 40), 0.5, 0.5, 1000, 600),
            PhysicalRect::new(50, 25, 100, 20)
        );
    }

    #[test]
    fn qr_bounds_map_back_to_frame_coordinates() {
        let bounds = [
            rqrr::Point { x: 30, y: 10 },
            rqrr::Point { x: 90, y: 14 },
            rqrr::Point { x: 86, y: 74 },
            rqrr::Point { x: 26, y: 70 },
        ];
        assert_eq!(
            qr_rect(bounds, 100, 100, 400, 200),
            PhysicalRect::new(104, 20, 256, 128)
        );
    }

    #[test]
    fn decorative_noise_filters_box_drawing_and_shapes() {
        assert!(is_decorative_noise("│"));
        assert!(is_decorative_noise("┌──────────────────┐"));
        assert!(is_decorative_noise("└──────────────────┘"));
        assert!(is_decorative_noise("▀▄█"));
        assert!(is_decorative_noise("▼"));
        assert!(is_decorative_noise("▲"));
        assert!(!is_decorative_noise("Mem(m)▼"));
        assert!(!is_decorative_noise("│ Processes │"));
        assert!(!is_decorative_noise("hello"));
        assert!(!is_decorative_noise(""));
    }

    #[test]
    fn terminal_rows_keep_hard_breaks() {
        let lines = vec![
            build_line(
                "216517 rclone 0.0% 75MiB 0B/s".to_owned(),
                PhysicalRect::new(80, 180, 600, 18),
            ),
            build_line(
                "26119 sing-box 0.5% 35MiB 0B/s".to_owned(),
                PhysicalRect::new(80, 200, 600, 18),
            ),
            build_line(
                "216504 windwatch 0.0% 28MiB 0B/s".to_owned(),
                PhysicalRect::new(80, 220, 600, 18),
            ),
            build_line(
                "167 dockerd 0.0% 26MiB 0B/s".to_owned(),
                PhysicalRect::new(80, 240, 600, 18),
            ),
        ];
        let joined = join_ocr_lines(&lines);
        assert_eq!(joined.matches('\n').count(), 3);
        assert!(joined.starts_with("216517 rclone"));
        assert!(joined.contains("\n26119 sing-box"));
    }

    #[test]
    fn prose_paragraphs_still_soft_join() {
        let lines = vec![
            build_line(
                "The quick brown fox".to_owned(),
                PhysicalRect::new(0, 0, 190, 20),
            ),
            build_line(
                "jumps over the lazy dog near".to_owned(),
                PhysicalRect::new(0, 22, 190, 20),
            ),
            build_line(
                "the river bank on a sunny day".to_owned(),
                PhysicalRect::new(0, 44, 190, 20),
            ),
        ];
        let joined = join_ocr_lines(&lines);
        assert!(!joined.contains('\n'));
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    #[test]
    fn unsupported_platform_reports_an_error() {
        let output = recognize(blank_frame());
        assert!(output.text.is_empty());
        assert!(output.error.is_some());
    }
}
