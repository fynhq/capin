use core_types::{PhysicalRect, RgbaFrame};

use crate::OcrCode;

const QR_MAX_EDGE: u32 = 2048;
const BARCODE_MAX_PIXELS: u64 = 16_000_000;
const BARCODE_MAX_EXTENT: u32 = 512;
const BARCODE_MIN_TRANSITIONS: u32 = 8;
const BARCODE_MASK_PADDING: u32 = 4;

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

pub(crate) fn decode_codes(frame: &RgbaFrame) -> Vec<OcrCode> {
    let gray = gray_image(frame);
    let mut codes = decode_qr(&gray);
    codes.extend(decode_barcodes(&gray));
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
        {
            let rect = qr_rect(
                grid.bounds,
                scan_width,
                scan_height,
                gray.width(),
                gray.height(),
            );
            if !codes.iter().any(|code| rects_overlap(code.rect, rect)) {
                codes.push(OcrCode { content, rect });
            }
        }
    }
    codes
}

fn decode_barcodes(gray: &image::GrayImage) -> Vec<OcrCode> {
    let pixels = u64::from(gray.width()) * u64::from(gray.height());
    if pixels == 0 {
        return Vec::new();
    }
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

    let mut codes = scan_barcodes(scan.as_ref());
    let scale_x = gray.width() as f32 / scan.width() as f32;
    let scale_y = gray.height() as f32 / scan.height() as f32;
    for code in &mut codes {
        code.rect = scale_rect(code.rect, scale_x, scale_y, gray.width(), gray.height());
    }
    codes
}

fn scan_barcodes(gray: &image::GrayImage) -> Vec<OcrCode> {
    use rxing::oned::{MultiFormatOneDReader, OneDReader};

    let width = gray.width();
    let height = gray.height();
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let hints = rxing::DecodeHints {
        PossibleFormats: Some(BARCODE_FORMATS.into_iter().collect()),
        ..Default::default()
    };
    let mut reader = MultiFormatOneDReader::new(&hints);
    let Ok(source) = rxing::Luma8Source::new_with_slice(gray.as_raw(), width, height) else {
        return Vec::new();
    };
    let bitmap = rxing::BinaryBitmap::new(rxing::common::HybridBinarizer::new(source));
    let stride = width as usize;
    let data = gray.as_raw();
    let step = (height / 360).max(2);
    let mut codes: Vec<OcrCode> = Vec::new();
    let mut y = 0u32;
    while y < height {
        let segments = uncovered_segments(width, y, &codes);
        let row_start = y as usize * stride;
        let count: u32 = segments
            .iter()
            .filter_map(|&(left, right)| {
                transitions(&data[row_start + left as usize..row_start + right as usize])
            })
            .sum();
        if count < BARCODE_MIN_TRANSITIONS {
            y += step;
            continue;
        }
        let Ok(borrowed) = bitmap.get_black_row(y as usize) else {
            y += step;
            continue;
        };
        let mut row = borrowed.into_owned();
        clear_uncovered(&mut row, width, &segments);
        loop {
            let decoded = reader
                .decode_row(y, &row, &hints)
                .map(|result| (result, false))
                .or_else(|_| {
                    let mut reversed = row.clone();
                    reversed.reverse();
                    reader
                        .decode_row(y, &reversed, &hints)
                        .map(|result| (result, true))
                });
            let Ok((result, reversed)) = decoded else {
                break;
            };
            let (content, points) = barcode_hit(result, y, width, reversed);
            let Some(rect) = barcode_rect(gray, &points) else {
                break;
            };
            let left = rect.origin.x.max(0) as u32;
            let right = (i64::from(rect.origin.x) + i64::from(rect.size.width))
                .clamp(0, i64::from(width)) as u32;
            let mask_left = left.saturating_sub(BARCODE_MASK_PADDING);
            let mask_right = right.saturating_add(BARCODE_MASK_PADDING).min(width);
            if mask_right <= mask_left || !clear_range(&mut row, mask_left, mask_right) {
                break;
            }
            if !content.is_empty() && !codes.iter().any(|code| rects_overlap(code.rect, rect)) {
                codes.push(OcrCode { content, rect });
            }
        }
        y += step;
    }
    codes
}

fn uncovered_segments(width: u32, y: u32, codes: &[OcrCode]) -> Vec<(u32, u32)> {
    let mut covered: Vec<(u32, u32)> = codes
        .iter()
        .filter_map(|code| {
            let top = i64::from(code.rect.origin.y);
            let bottom = top + i64::from(code.rect.size.height);
            let row = i64::from(y);
            if row < top || row >= bottom {
                return None;
            }
            let left = (code.rect.origin.x.max(0) as u32).min(width);
            let right = (i64::from(code.rect.origin.x) + i64::from(code.rect.size.width))
                .clamp(0, i64::from(width)) as u32;
            (right > left).then_some((left, right))
        })
        .collect();
    covered.sort_unstable();
    let mut segments = Vec::with_capacity(covered.len() + 1);
    let mut cursor = 0u32;
    for (left, right) in covered {
        if left > cursor {
            segments.push((cursor, left));
        }
        cursor = cursor.max(right);
    }
    if cursor < width {
        segments.push((cursor, width));
    }
    segments
}

fn clear_uncovered(row: &mut rxing::common::BitArray, width: u32, segments: &[(u32, u32)]) {
    let mut cursor = 0u32;
    for &(left, right) in segments {
        for x in cursor..left {
            row.unset(x as usize);
        }
        cursor = cursor.max(right);
    }
    for x in cursor..width {
        row.unset(x as usize);
    }
}

fn clear_range(row: &mut rxing::common::BitArray, left: u32, right: u32) -> bool {
    let mut cleared = false;
    for x in left..right {
        if row.get(x as usize) {
            row.unset(x as usize);
            cleared = true;
        }
    }
    cleared
}

fn rects_overlap(a: PhysicalRect, b: PhysicalRect) -> bool {
    i64::from(a.origin.x) < b.right()
        && i64::from(b.origin.x) < a.right()
        && i64::from(a.origin.y) < b.bottom()
        && i64::from(b.origin.y) < a.bottom()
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

    struct Matrix {
        width: u32,
        height: u32,
        bits: Vec<bool>,
    }

    fn blank_frame() -> RgbaFrame {
        RgbaFrame::from_pixels(32, 32, vec![255; 32 * 32 * 4]).unwrap()
    }

    fn render_matrix(
        content: &str,
        format: rxing::BarcodeFormat,
        width: i32,
        height: i32,
    ) -> Matrix {
        use rxing::{MultiFormatWriter, Writer as _};

        let mut hints = rxing::EncodeHints::default();
        if format == rxing::BarcodeFormat::QR_CODE {
            hints.CharacterSet = Some("UTF-8".to_owned());
        }
        let matrix = MultiFormatWriter
            .encode_with_hints(content, &format, width, height, &hints)
            .expect("encode a barcode");
        let width = matrix.width();
        let height = matrix.height();
        let mut bits = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                bits.push(matrix.get(x, y));
            }
        }
        Matrix {
            width,
            height,
            bits,
        }
    }

    fn paste(
        pixels: &mut [u8],
        canvas_width: u32,
        left: u32,
        top: u32,
        matrix: &Matrix,
        mirrored: bool,
    ) {
        for y in 0..matrix.height {
            for x in 0..matrix.width {
                let source_x = if mirrored { matrix.width - 1 - x } else { x };
                if matrix.bits[(y * matrix.width + source_x) as usize] {
                    let offset = (((top + y) * canvas_width + left + x) * 4) as usize;
                    pixels[offset..offset + 3].fill(0);
                }
            }
        }
    }

    fn white_canvas(width: u32, height: u32) -> Vec<u8> {
        vec![255u8; (width * height * 4) as usize]
    }

    fn frame_from_canvas(width: u32, height: u32, pixels: Vec<u8>) -> RgbaFrame {
        RgbaFrame::from_pixels(width, height, pixels).unwrap()
    }

    fn render_barcode(
        content: &str,
        format: rxing::BarcodeFormat,
        mirrored: bool,
    ) -> (RgbaFrame, u32, u32) {
        let matrix = render_matrix(content, format, 480, 140);
        let margin = 64u32;
        let width = matrix.width + margin * 2;
        let height = matrix.height + margin * 2;
        let mut pixels = white_canvas(width, height);
        paste(&mut pixels, width, margin, margin, &matrix, mirrored);
        (
            frame_from_canvas(width, height, pixels),
            margin,
            matrix.height,
        )
    }

    #[test]
    fn blank_frame_has_no_codes() {
        assert!(decode_codes(&blank_frame()).is_empty());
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
    fn stacked_barcodes_are_all_decoded() {
        let first = render_matrix("1697", rxing::BarcodeFormat::CODE_128, 480, 140);
        let second = render_matrix("860531079716281", rxing::BarcodeFormat::CODE_128, 480, 140);
        let width = first.width.max(second.width) + 128;
        let second_top = 64 + first.height + 64;
        let height = second_top + second.height + 64;
        let mut pixels = white_canvas(width, height);
        paste(&mut pixels, width, 64, 64, &first, false);
        paste(&mut pixels, width, 64, second_top, &second, false);
        let frame = frame_from_canvas(width, height, pixels);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 2);
        let first_code = codes
            .iter()
            .find(|code| code.content == "1697")
            .expect("first barcode");
        let second_code = codes
            .iter()
            .find(|code| code.content == "860531079716281")
            .expect("second barcode");
        assert!(first_code.rect.origin.y <= 64 + 4);
        assert!(
            first_code.rect.origin.y + first_code.rect.size.height as i32
                >= 64 + first.height as i32 - 4
        );
        assert!(second_code.rect.origin.y <= second_top as i32 + 4);
        assert!(
            second_code.rect.origin.y + second_code.rect.size.height as i32
                >= second_top as i32 + second.height as i32 - 4
        );
    }

    #[test]
    fn side_by_side_barcodes_are_all_decoded() {
        let first = render_matrix("LEFT-1", rxing::BarcodeFormat::CODE_128, 320, 140);
        let second = render_matrix("RIGHT-2", rxing::BarcodeFormat::CODE_128, 320, 140);
        let gap = 64u32;
        let width = 64 + first.width + gap + second.width + 64;
        let second_left = 64 + first.width + gap;
        let height = first.height.max(second.height) + 128;
        let mut pixels = white_canvas(width, height);
        paste(&mut pixels, width, 64, 64, &first, false);
        paste(&mut pixels, width, second_left, 64, &second, false);
        let frame = frame_from_canvas(width, height, pixels);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 2);
        let left = codes
            .iter()
            .find(|code| code.content == "LEFT-1")
            .expect("left barcode");
        let right = codes
            .iter()
            .find(|code| code.content == "RIGHT-2")
            .expect("right barcode");
        assert!(left.rect.origin.x < right.rect.origin.x);
        assert!(left.rect.origin.x + left.rect.size.width as i32 <= right.rect.origin.x + 2);
    }

    #[test]
    fn identical_barcodes_at_different_positions_are_both_decoded() {
        let matrix = render_matrix("CAPIN-123", rxing::BarcodeFormat::CODE_128, 480, 140);
        let width = matrix.width + 128;
        let second_top = 64 + matrix.height + 64;
        let height = second_top + matrix.height + 64;
        let mut pixels = white_canvas(width, height);
        paste(&mut pixels, width, 64, 64, &matrix, false);
        paste(&mut pixels, width, 64, second_top, &matrix, false);
        let frame = frame_from_canvas(width, height, pixels);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 2);
        assert!(codes.iter().all(|code| code.content == "CAPIN-123"));
        let mut origins: Vec<i32> = codes.iter().map(|code| code.rect.origin.y).collect();
        origins.sort_unstable();
        assert!(origins[1] - origins[0] > matrix.height as i32);
    }

    #[test]
    fn qr_and_barcode_are_both_decoded() {
        let qr = render_matrix(
            "HTTPS://EXAMPLE.COM/CAPIN",
            rxing::BarcodeFormat::QR_CODE,
            240,
            240,
        );
        let barcode = render_matrix("CAPIN-456", rxing::BarcodeFormat::CODE_128, 480, 140);
        let width = qr.width.max(barcode.width) + 128;
        let bar_top = 64 + qr.height + 48;
        let height = bar_top + barcode.height + 64;
        let mut pixels = white_canvas(width, height);
        paste(&mut pixels, width, 64, 64, &qr, false);
        paste(&mut pixels, width, 64, bar_top, &barcode, false);
        let frame = frame_from_canvas(width, height, pixels);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 2);
        assert!(
            codes
                .iter()
                .any(|code| code.content == "HTTPS://EXAMPLE.COM/CAPIN")
        );
        assert!(codes.iter().any(|code| code.content == "CAPIN-456"));
    }

    #[test]
    fn multiple_qr_codes_are_all_decoded() {
        let first = render_matrix(
            "HTTPS://EXAMPLE.COM/ONE",
            rxing::BarcodeFormat::QR_CODE,
            240,
            240,
        );
        let second = render_matrix(
            "HTTPS://EXAMPLE.COM/TWO",
            rxing::BarcodeFormat::QR_CODE,
            240,
            240,
        );
        let gap = 48u32;
        let width = 64 + first.width + gap + second.width + 64;
        let second_left = 64 + first.width + gap;
        let height = first.height.max(second.height) + 128;
        let mut pixels = white_canvas(width, height);
        paste(&mut pixels, width, 64, 64, &first, false);
        paste(&mut pixels, width, second_left, 64, &second, false);
        let frame = frame_from_canvas(width, height, pixels);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 2);
        assert!(
            codes
                .iter()
                .any(|code| code.content == "HTTPS://EXAMPLE.COM/ONE")
        );
        assert!(
            codes
                .iter()
                .any(|code| code.content == "HTTPS://EXAMPLE.COM/TWO")
        );
    }

    #[test]
    fn identical_qr_codes_at_different_positions_are_both_decoded() {
        let matrix = render_matrix(
            "HTTPS://EXAMPLE.COM/SAME",
            rxing::BarcodeFormat::QR_CODE,
            240,
            240,
        );
        let gap = 48u32;
        let width = 64 + matrix.width + gap + matrix.width + 64;
        let second_left = 64 + matrix.width + gap;
        let height = matrix.height + 128;
        let mut pixels = white_canvas(width, height);
        paste(&mut pixels, width, 64, 64, &matrix, false);
        paste(&mut pixels, width, second_left, 64, &matrix, false);
        let frame = frame_from_canvas(width, height, pixels);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 2);
        assert!(
            codes
                .iter()
                .all(|code| code.content == "HTTPS://EXAMPLE.COM/SAME")
        );
        let mut origins: Vec<i32> = codes.iter().map(|code| code.rect.origin.x).collect();
        origins.sort_unstable();
        assert!(origins[1] - origins[0] > matrix.width as i32);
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
}
