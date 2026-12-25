use core_types::{PhysicalRect, RgbaFrame};

use crate::OcrCode;

const QR_MAX_EDGE: u32 = 2048;
const QR_RETRY_BLUR_SIGMA: f32 = 0.8;
const QR_LOCAL_RETRY_MAX_EDGE: u32 = 1024;
const QR_LOCAL_RETRY_SCALE: u32 = 2;
const QR_LOCAL_RETRY_PASSES: [(u32, i32); 2] = [(21, 14), (25, 16)];
const BARCODE_MAX_PIXELS: u64 = 16_000_000;
const BARCODE_MAX_EXTENT: u32 = 512;
const BARCODE_MIN_TRANSITIONS: u32 = 8;
const BARCODE_MASK_PADDING: u32 = 4;
const BARCODE_UPSCALE_MAX_EDGE: u32 = 1024;
const BARCODE_UPSCALE: u32 = 2;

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
    let scan: std::borrow::Cow<'_, image::GrayImage> = if long_edge > QR_MAX_EDGE {
        let scale = QR_MAX_EDGE as f32 / long_edge as f32;
        std::borrow::Cow::Owned(image::imageops::resize(
            gray,
            ((gray.width() as f32 * scale).round() as u32).max(1),
            ((gray.height() as f32 * scale).round() as u32).max(1),
            image::imageops::FilterType::Triangle,
        ))
    } else {
        std::borrow::Cow::Borrowed(gray)
    };

    let codes = decode_qr_rqrr(scan.as_ref(), gray.width(), gray.height());
    if !codes.is_empty() {
        return codes;
    }
    let mut codes = decode_qr_rxing(scan.as_ref());
    if codes.is_empty() {
        let softened = image::imageops::blur(scan.as_ref(), QR_RETRY_BLUR_SIGMA);
        codes = decode_qr_rxing(&softened);
    }
    if codes.is_empty() {
        codes = decode_qr_local(scan.as_ref());
    }
    let scale_x = gray.width() as f32 / scan.width() as f32;
    let scale_y = gray.height() as f32 / scan.height() as f32;
    for code in &mut codes {
        code.rect = scale_rect(code.rect, scale_x, scale_y, gray.width(), gray.height());
    }
    codes
}

fn decode_qr_rqrr(scan: &image::GrayImage, width: u32, height: u32) -> Vec<OcrCode> {
    let scan_width = scan.width();
    let scan_height = scan.height();
    let mut prepared = rqrr::PreparedImage::prepare(scan.clone());
    let mut codes: Vec<OcrCode> = Vec::new();
    for grid in prepared.detect_grids() {
        if let Ok((_, content)) = grid.decode()
            && !content.is_empty()
        {
            let rect = qr_rect(grid.bounds, scan_width, scan_height, width, height);
            if !codes.iter().any(|code| rects_overlap(code.rect, rect)) {
                codes.push(OcrCode { content, rect });
            }
        }
    }
    codes
}

fn decode_qr_rxing(gray: &image::GrayImage) -> Vec<OcrCode> {
    use rxing::common::HybridBinarizer;
    use rxing::{BarcodeFormat, BinaryBitmap, DecodeHints, MultiFormatReader, Reader as _};

    let width = gray.width();
    let height = gray.height();
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let hints = DecodeHints {
        PossibleFormats: Some([BarcodeFormat::QR_CODE].into_iter().collect()),
        TryHarder: Some(true),
        ..Default::default()
    };
    let Ok(source) = rxing::Luma8Source::new_with_slice(gray.as_raw(), width, height) else {
        return Vec::new();
    };
    let mut bitmap = BinaryBitmap::new(HybridBinarizer::new(source));
    let mut reader = MultiFormatReader::default();
    let Ok(result) = reader.decode_with_hints(&mut bitmap, &hints) else {
        return Vec::new();
    };
    let content = result.getText().trim().to_owned();
    if content.is_empty() {
        return Vec::new();
    }
    let Some(rect) = qr_points_rect(result.getPoints(), width, height) else {
        return Vec::new();
    };
    vec![OcrCode { content, rect }]
}

fn decode_qr_local(scan: &image::GrayImage) -> Vec<OcrCode> {
    if scan.width().max(scan.height()) > QR_LOCAL_RETRY_MAX_EDGE {
        return Vec::new();
    }
    let upscaled = upscale_bicubic(scan, QR_LOCAL_RETRY_SCALE);
    for (window, delta) in QR_LOCAL_RETRY_PASSES {
        let binary = local_mean_threshold(&upscaled, window, delta);
        let mut codes = decode_qr_rxing(&binary);
        if !codes.is_empty() {
            let inverse = 1.0 / QR_LOCAL_RETRY_SCALE as f32;
            for code in &mut codes {
                code.rect = scale_rect(code.rect, inverse, inverse, scan.width(), scan.height());
            }
            return codes;
        }
    }
    Vec::new()
}

fn upscale_bicubic(gray: &image::GrayImage, factor: u32) -> image::GrayImage {
    let width = gray.width() as usize;
    let height = gray.height() as usize;
    if width == 0 || height == 0 || factor == 0 {
        return gray.clone();
    }
    let target_width = width * factor as usize;
    let target_height = height * factor as usize;
    let step = 1.0 / factor as f32;
    let source = gray.as_raw();
    let mut horizontal = vec![0u8; target_width * height];
    for y in 0..height {
        let row = &source[y * width..(y + 1) * width];
        for x in 0..target_width {
            let position = (x as f32 + 0.5) * step - 0.5;
            let base = position.floor() as i64;
            let fraction = position - base as f32;
            let sample = |index: i64| row[index.clamp(0, width as i64 - 1) as usize] as f32;
            horizontal[y * target_width + x] = cubic_sample(
                sample(base - 1),
                sample(base),
                sample(base + 1),
                sample(base + 2),
                fraction,
            );
        }
    }
    let mut upscaled = image::GrayImage::new(target_width as u32, target_height as u32);
    let output = upscaled.as_mut();
    for y in 0..target_height {
        let position = (y as f32 + 0.5) * step - 0.5;
        let base = position.floor() as i64;
        let fraction = position - base as f32;
        let row_offset = |index: i64| index.clamp(0, height as i64 - 1) as usize * target_width;
        let (above, current, next, below) = (
            row_offset(base - 1),
            row_offset(base),
            row_offset(base + 1),
            row_offset(base + 2),
        );
        for x in 0..target_width {
            output[y * target_width + x] = cubic_sample(
                horizontal[above + x] as f32,
                horizontal[current + x] as f32,
                horizontal[next + x] as f32,
                horizontal[below + x] as f32,
                fraction,
            );
        }
    }
    upscaled
}

fn cubic_sample(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> u8 {
    let t2 = t * t;
    let t3 = t2 * t;
    let value = 0.5
        * (2.0 * p1
            + (p2 - p0) * t
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
            + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3);
    value.round().clamp(0.0, 255.0) as u8
}

fn local_mean_threshold(gray: &image::GrayImage, window: u32, delta: i32) -> image::GrayImage {
    let width = gray.width() as usize;
    let height = gray.height() as usize;
    if width == 0 || height == 0 {
        return gray.clone();
    }
    let stride = width + 1;
    let mut integral = vec![0u32; stride * (height + 1)];
    let source = gray.as_raw();
    for y in 0..height {
        let mut row_sum = 0u32;
        for x in 0..width {
            row_sum += u32::from(source[y * width + x]);
            integral[(y + 1) * stride + x + 1] = integral[y * stride + x + 1] + row_sum;
        }
    }
    let half = (window / 2) as i32;
    let mut binary = image::GrayImage::new(gray.width(), gray.height());
    let output = binary.as_mut();
    for y in 0..height {
        let top = (y as i32 - half).max(0) as usize;
        let bottom = ((y as i32 + half + 1).min(height as i32)) as usize;
        for x in 0..width {
            let left = (x as i32 - half).max(0) as usize;
            let right = ((x as i32 + half + 1).min(width as i32)) as usize;
            let sum = i64::from(integral[bottom * stride + right])
                - i64::from(integral[top * stride + right])
                - i64::from(integral[bottom * stride + left])
                + i64::from(integral[top * stride + left]);
            let count = (bottom - top) * (right - left);
            let mean = sum / count as i64;
            let dark = i64::from(source[y * width + x]) < mean - i64::from(delta);
            output[y * width + x] = if dark { 0 } else { 255 };
        }
    }
    binary
}

fn qr_points_rect(points: &[rxing::Point], width: u32, height: u32) -> Option<PhysicalRect> {
    let max_x = width as f32;
    let max_y = height as f32;
    let mut left = f32::MAX;
    let mut top = f32::MAX;
    let mut right = f32::MIN;
    let mut bottom = f32::MIN;
    for point in points {
        if !point.x.is_finite() || !point.y.is_finite() {
            continue;
        }
        let x = point.x.clamp(0.0, max_x);
        let y = point.y.clamp(0.0, max_y);
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    if left >= right || top >= bottom {
        return None;
    }
    let left = left.floor() as i32;
    let top = top.floor() as i32;
    let right = (right.ceil() as i32).min(width as i32);
    let bottom = (bottom.ceil() as i32).min(height as i32);
    Some(PhysicalRect::new(
        left,
        top,
        (right - left).max(1) as u32,
        (bottom - top).max(1) as u32,
    ))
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
    if codes.is_empty() && gray.width().max(gray.height()) <= BARCODE_UPSCALE_MAX_EDGE {
        let upscaled = upscale_bicubic(scan.as_ref(), BARCODE_UPSCALE);
        let inverse = 1.0 / BARCODE_UPSCALE as f32;
        for mut code in scan_barcodes(&upscaled) {
            code.rect = scale_rect(code.rect, inverse, inverse, scan.width(), scan.height());
            codes.push(code);
        }
    }
    let scale_x = gray.width() as f32 / scan.width() as f32;
    let scale_y = gray.height() as f32 / scan.height() as f32;
    for code in &mut codes {
        code.rect = scale_rect(code.rect, scale_x, scale_y, gray.width(), gray.height());
    }
    codes
}

fn scan_barcodes(gray: &image::GrayImage) -> Vec<OcrCode> {
    let mut codes = scan_barcode_rows(gray);
    let source_height = gray.height();
    let rotated = image::imageops::rotate90(gray);
    for mut code in scan_barcode_rows(&rotated) {
        code.rect = unrotate90_rect(code.rect, source_height);
        if !codes
            .iter()
            .any(|existing| rects_overlap(existing.rect, code.rect))
        {
            codes.push(code);
        }
    }
    codes
}

fn scan_barcode_rows(gray: &image::GrayImage) -> Vec<OcrCode> {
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
            let (content, span) = barcode_hit(result, width, reversed);
            let Some((left, right)) = span else {
                break;
            };
            let (left, right) = expand_barcode_span(&row, left, right, width);
            let Some(rect) = barcode_rect(gray, left, right, y) else {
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
    width: u32,
    reversed: bool,
) -> (String, Option<(u32, u32)>) {
    let mut left = f32::MAX;
    let mut right = f32::MIN;
    for point in result.getPoints() {
        if !point.x.is_finite() {
            continue;
        }
        let x = if reversed {
            width as f32 - point.x - 1.0
        } else {
            point.x
        };
        let x = x.clamp(0.0, width as f32);
        left = left.min(x);
        right = right.max(x);
    }
    let text = result.getText().trim().to_owned();
    if left == f32::MAX {
        return (text, None);
    }
    let start = left.floor() as u32;
    let end = (right.ceil() as u32).min(width);
    let span = (start < width && end > start + 1).then_some((start, end));
    (text, span)
}

fn expand_barcode_span(
    row: &rxing::common::BitArray,
    left: u32,
    right: u32,
    width: u32,
) -> (u32, u32) {
    if left >= right || right > width {
        return (left, right);
    }
    let mut max_run = 1u32;
    let mut run = 1u32;
    let mut previous = row.get(left as usize);
    for x in (left + 1)..right {
        let current = row.get(x as usize);
        if current == previous {
            run += 1;
            max_run = max_run.max(run);
        } else {
            previous = current;
            run = 1;
        }
    }
    let gap = (max_run + max_run / 2).max(max_run + 2);
    let limit = gap.saturating_mul(4).max(16);
    let left_floor = left.saturating_sub(limit);
    let mut new_left = left;
    let mut white = 0u32;
    let mut x = left;
    while x > left_floor {
        x -= 1;
        if row.get(x as usize) {
            new_left = x;
            white = 0;
        } else {
            white += 1;
            if white >= gap {
                break;
            }
        }
    }
    let right_ceil = right.saturating_add(limit).min(width);
    let mut new_right = right;
    let mut white = 0u32;
    let mut x = right;
    while x < right_ceil {
        if row.get(x as usize) {
            new_right = x + 1;
            white = 0;
        } else {
            white += 1;
            if white >= gap {
                break;
            }
        }
        x += 1;
    }
    (new_left, new_right)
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

fn unrotate90_rect(rect: PhysicalRect, source_height: u32) -> PhysicalRect {
    PhysicalRect::new(
        rect.origin.y,
        (i64::from(source_height) - rect.right()) as i32,
        rect.size.height,
        rect.size.width,
    )
}

fn barcode_rect(
    gray: &image::GrayImage,
    left: u32,
    right: u32,
    center: u32,
) -> Option<PhysicalRect> {
    let width = gray.width();
    let height = gray.height();
    if width == 0 || height == 0 || left >= right || right > width {
        return None;
    }
    let center = center.min(height - 1);
    let (band_top, band_bottom) = horizontal_extent(gray, center, left, right)
        .unwrap_or_else(|| fallback_extent(center, (right - left) as f32, height));
    Some(PhysicalRect::new(
        left as i32,
        band_top as i32,
        right - left,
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

    fn rotate_frame(frame: &RgbaFrame) -> RgbaFrame {
        let width = frame.width();
        let height = frame.height();
        let source = frame.packed_pixels();
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let from = ((y * width + x) * 4) as usize;
                let to_x = height - 1 - y;
                let to_y = x;
                let to = ((to_y * height + to_x) * 4) as usize;
                pixels[to..to + 4].copy_from_slice(&source[from..from + 4]);
            }
        }
        frame_from_canvas(height, width, pixels)
    }

    fn rotated_matrix(matrix: &Matrix) -> Matrix {
        let width = matrix.height;
        let height = matrix.width;
        let mut bits = vec![false; (width * height) as usize];
        for y in 0..matrix.height {
            for x in 0..matrix.width {
                let to_x = matrix.height - 1 - y;
                let to_y = x;
                bits[(to_y * width + to_x) as usize] = matrix.bits[(y * matrix.width + x) as usize];
            }
        }
        Matrix {
            width,
            height,
            bits,
        }
    }

    fn black_bounds(matrix: &Matrix) -> (u32, u32, u32, u32) {
        let mut min_x = matrix.width;
        let mut min_y = matrix.height;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        for y in 0..matrix.height {
            for x in 0..matrix.width {
                if matrix.bits[(y * matrix.width + x) as usize] {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
        (min_x, min_y, max_x, max_y)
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
    fn hover_rect_covers_full_barcode_width() {
        for (format, content) in [
            (rxing::BarcodeFormat::CODE_128, "CAPIN-123"),
            (rxing::BarcodeFormat::EAN_13, "5901234123457"),
        ] {
            let matrix = render_matrix(content, format, 480, 140);
            let margin = 64u32;
            let width = matrix.width + margin * 2;
            let height = matrix.height + margin * 2;
            let mut pixels = white_canvas(width, height);
            paste(&mut pixels, width, margin, margin, &matrix, false);
            let (min_x, _, max_x, _) = black_bounds(&matrix);
            let frame = frame_from_canvas(width, height, pixels);
            let codes = decode_codes(&frame);
            assert_eq!(codes.len(), 1);
            let rect = codes[0].rect;
            let expected_left = (margin + min_x) as i32;
            let expected_right = (margin + max_x + 1) as i64;
            assert!(
                rect.origin.x >= expected_left - 2 && rect.origin.x <= expected_left + 2,
                "content {content} left {} expected {expected_left}",
                rect.origin.x
            );
            assert!(
                rect.right() >= expected_right - 2 && rect.right() <= expected_right + 2,
                "content {content} right {} expected {expected_right}",
                rect.right()
            );
        }
    }

    #[test]
    fn vertical_barcode_decodes_with_mapped_bounds() {
        let matrix = render_matrix("CAPIN-123", rxing::BarcodeFormat::CODE_128, 480, 140);
        let margin = 64u32;
        let width = matrix.width + margin * 2;
        let height = matrix.height + margin * 2;
        let mut pixels = white_canvas(width, height);
        paste(&mut pixels, width, margin, margin, &matrix, false);
        let frame = frame_from_canvas(width, height, pixels);
        let (min_x, min_y, max_x, max_y) = black_bounds(&matrix);
        let frame_width = i64::from(frame.width());
        let frame_height = i64::from(frame.height());
        let left = i64::from(margin) + i64::from(min_x);
        let right = i64::from(margin) + i64::from(max_x) + 1;
        let top = i64::from(margin) + i64::from(min_y);
        let bottom = i64::from(margin) + i64::from(max_y) + 1;
        for turns in [1u8, 3u8] {
            let mut turned = rotate_frame(&frame);
            for _ in 1..turns {
                turned = rotate_frame(&turned);
            }
            let codes = decode_codes(&turned);
            assert_eq!(codes.len(), 1, "turns {turns}");
            assert_eq!(codes[0].content, "CAPIN-123");
            let rect = codes[0].rect;
            let (expected_left, expected_top, expected_right, expected_bottom) = if turns == 1 {
                (frame_height - bottom, left, frame_height - top, right)
            } else {
                (top, frame_width - right, bottom, frame_width - left)
            };
            let actual_left = i64::from(rect.origin.x);
            let actual_top = i64::from(rect.origin.y);
            assert!(
                (actual_left - expected_left).abs() <= 4,
                "turns {turns} left {actual_left} expected {expected_left}"
            );
            assert!(
                (actual_top - expected_top).abs() <= 4,
                "turns {turns} top {actual_top} expected {expected_top}"
            );
            assert!(
                (rect.right() - expected_right).abs() <= 4,
                "turns {turns} right {} expected {expected_right}",
                rect.right()
            );
            assert!(
                (rect.bottom() - expected_bottom).abs() <= 4,
                "turns {turns} bottom {} expected {expected_bottom}",
                rect.bottom()
            );
        }
    }

    #[test]
    fn horizontal_and_vertical_barcodes_are_all_decoded() {
        let horizontal = render_matrix("HORIZONTAL-1", rxing::BarcodeFormat::CODE_128, 480, 140);
        let vertical = rotated_matrix(&render_matrix(
            "VERTICAL-2",
            rxing::BarcodeFormat::CODE_128,
            480,
            140,
        ));
        let margin = 64u32;
        let gap = 64u32;
        let vertical_left = margin + horizontal.width + gap;
        let width = vertical_left + vertical.width + margin;
        let height = margin + horizontal.height.max(vertical.height) + margin;
        let mut pixels = white_canvas(width, height);
        paste(&mut pixels, width, margin, margin, &horizontal, false);
        paste(&mut pixels, width, vertical_left, margin, &vertical, false);
        let (min_x, min_y, max_x, max_y) = black_bounds(&vertical);
        let frame = frame_from_canvas(width, height, pixels);
        let codes = decode_codes(&frame);
        assert_eq!(codes.len(), 2);
        assert!(codes.iter().any(|code| code.content == "HORIZONTAL-1"));
        let vertical_code = codes
            .iter()
            .find(|code| code.content == "VERTICAL-2")
            .expect("vertical barcode");
        let rect = vertical_code.rect;
        let expected_left = (vertical_left + min_x) as i32;
        let expected_right = (vertical_left + max_x + 1) as i64;
        let expected_top = (margin + min_y) as i32;
        let expected_bottom = (margin + max_y + 1) as i64;
        assert!(
            rect.origin.x >= expected_left - 2 && rect.origin.x <= expected_left + 2,
            "left {} expected {expected_left}",
            rect.origin.x
        );
        assert!(
            rect.right() >= expected_right - 2 && rect.right() <= expected_right + 2,
            "right {} expected {expected_right}",
            rect.right()
        );
        assert!(
            rect.origin.y >= expected_top - 2 && rect.origin.y <= expected_top + 2,
            "top {} expected {expected_top}",
            rect.origin.y
        );
        assert!(
            rect.bottom() >= expected_bottom - 2 && rect.bottom() <= expected_bottom + 2,
            "bottom {} expected {expected_bottom}",
            rect.bottom()
        );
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

    fn degraded_qr_gray(content: &str) -> (image::GrayImage, u32, u32, u32, u32) {
        let matrix = render_matrix(content, rxing::BarcodeFormat::QR_CODE, 156, 156);
        let margin = 24u32;
        let width = matrix.width + margin * 2;
        let height = matrix.height + margin * 2;
        let mut gray = image::GrayImage::from_pixel(width, height, image::Luma([150]));
        for y in 0..matrix.height {
            for x in 0..matrix.width {
                let value = if matrix.bits[(y * matrix.width + x) as usize] {
                    25
                } else {
                    150
                };
                gray.put_pixel(margin + x, margin + y, image::Luma([value]));
            }
        }
        let (min_x, min_y, max_x, max_y) = black_bounds(&matrix);
        (
            image::imageops::blur(&gray, 0.9),
            margin + min_x,
            margin + min_y,
            margin + max_x + 1,
            margin + max_y + 1,
        )
    }

    #[test]
    fn degraded_qr_falls_back_to_rxing() {
        let content = "https://www.cloud-print.com.cn/prod-api/code?iemi=866538079213940";
        let (gray, left, top, right, bottom) = degraded_qr_gray(content);
        assert!(decode_qr_rqrr(&gray, gray.width(), gray.height()).is_empty());
        let codes = decode_qr(&gray);
        assert_eq!(codes.len(), 1, "codes: {codes:?}");
        assert_eq!(codes[0].content, content);
        let rect = codes[0].rect;
        assert!((i64::from(rect.origin.x) - i64::from(left)).abs() <= 4);
        assert!((i64::from(rect.origin.y) - i64::from(top)).abs() <= 4);
        assert!((rect.right() - i64::from(right)).abs() <= 4);
        assert!((rect.bottom() - i64::from(bottom)).abs() <= 4);
    }

    #[test]
    fn soft_low_contrast_qr_decodes_after_blur_retry() {
        let content = "https://waybill.example.com/user/wechat/100001/?uid=860000000000001&shareCode=1001&userVerified=true";
        let (frame, left, top, right, bottom) = soft_low_contrast_qr_frame(content);
        let gray = gray_image(&frame);
        assert!(decode_qr_rqrr(&gray, gray.width(), gray.height()).is_empty());
        assert!(decode_qr_rxing(&gray).is_empty());
        let codes = decode_qr(&gray);
        assert_eq!(codes.len(), 1, "codes: {codes:?}");
        assert_eq!(codes[0].content, content);
        let rect = codes[0].rect;
        assert!((i64::from(rect.origin.x) - i64::from(left)).abs() <= 4);
        assert!((i64::from(rect.origin.y) - i64::from(top)).abs() <= 4);
        assert!((rect.right() - i64::from(right)).abs() <= 4);
        assert!((rect.bottom() - i64::from(bottom)).abs() <= 4);
    }

    fn soft_low_contrast_qr_frame(content: &str) -> (RgbaFrame, u32, u32, u32, u32) {
        let matrix = render_matrix(content, rxing::BarcodeFormat::QR_CODE, 212, 212);
        let margin = 40u32;
        let width = matrix.width + margin * 2;
        let height = matrix.height + margin * 2;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let dark = x >= margin
                    && y >= margin
                    && x < margin + matrix.width
                    && y < margin + matrix.height
                    && matrix.bits[((y - margin) * matrix.width + (x - margin)) as usize];
                let base = if dark { 90i32 } else { 150 };
                let hash = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663))
                    .wrapping_mul(2_654_435_761);
                let noise = (hash >> 24) as i32 % 61 - 30;
                let value = (base + noise).clamp(0, 255) as u8;
                let offset = ((y * width + x) * 4) as usize;
                pixels[offset..offset + 4].copy_from_slice(&[value, value, value, 255]);
            }
        }
        let (min_x, min_y, max_x, max_y) = black_bounds(&matrix);
        (
            frame_from_canvas(width, height, pixels),
            margin + min_x,
            margin + min_y,
            margin + max_x + 1,
            margin + max_y + 1,
        )
    }

    #[test]
    fn rxing_qr_fallback_decodes_non_ascii_content() {
        let content = "https://example.com/caf\u{e9}/menu?q=1";
        let (gray, _, _, _, _) = degraded_qr_gray(content);
        let codes = decode_qr_rxing(&gray);
        assert_eq!(codes.len(), 1, "codes: {codes:?}");
        assert_eq!(codes[0].content, content);
    }

    fn low_res_photo_qr_gray(content: &str) -> (image::GrayImage, u32, u32, u32, u32) {
        let matrix = render_matrix(content, rxing::BarcodeFormat::QR_CODE, 360, 360);
        let margin = 90u32;
        let width = matrix.width + margin * 2;
        let height = matrix.height + margin * 2;
        let mut gray = image::GrayImage::from_pixel(width, height, image::Luma([255]));
        for y in 0..matrix.height {
            for x in 0..matrix.width {
                if matrix.bits[(y * matrix.width + x) as usize] {
                    gray.put_pixel(margin + x, margin + y, image::Luma([0]));
                }
            }
        }
        let softened = image::imageops::blur(&gray, 2.25);
        let target = 116u32;
        let scaled_width = (width * target + 360 / 2) / 360;
        let scaled_height = (height * target + 360 / 2) / 360;
        let downscaled = image::imageops::resize(
            &softened,
            scaled_width,
            scaled_height,
            image::imageops::FilterType::Triangle,
        );
        let post = image::imageops::blur(&downscaled, 0.5);
        let mut noisy = image::GrayImage::new(scaled_width, scaled_height);
        for y in 0..scaled_height {
            for x in 0..scaled_width {
                let hash = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663))
                    .wrapping_mul(2_654_435_761);
                let noise = (hash >> 24) as i32 % 29 - 14;
                let value = (55 + i32::from(post.get_pixel(x, y)[0]) * 105 / 255 + noise)
                    .clamp(0, 180) as u8;
                noisy.put_pixel(x, y, image::Luma([value]));
            }
        }
        let scale =
            |value: u32| ((value as f32) * scaled_width as f32 / width as f32).round() as u32;
        let (min_x, min_y, max_x, max_y) = black_bounds(&matrix);
        (
            noisy,
            scale(margin + min_x),
            scale(margin + min_y),
            scale(margin + max_x + 1),
            scale(margin + max_y + 1),
        )
    }

    #[test]
    fn low_res_photo_qr_decodes_after_local_threshold() {
        let content = "https://waybill-galaxy.cainiao.com/user/index/868833080360220";
        let (gray, left, top, right, bottom) = low_res_photo_qr_gray(content);
        assert!(decode_qr_rqrr(&gray, gray.width(), gray.height()).is_empty());
        assert!(decode_qr_rxing(&gray).is_empty());
        let softened = image::imageops::blur(&gray, QR_RETRY_BLUR_SIGMA);
        assert!(decode_qr_rxing(&softened).is_empty());
        let codes = decode_qr(&gray);
        assert_eq!(codes.len(), 1, "codes: {codes:?}");
        assert_eq!(codes[0].content, content);
        let rect = codes[0].rect;
        assert!((i64::from(rect.origin.x) - i64::from(left)).abs() <= 6);
        assert!((i64::from(rect.origin.y) - i64::from(top)).abs() <= 6);
        assert!((rect.right() - i64::from(right)).abs() <= 6);
        assert!((rect.bottom() - i64::from(bottom)).abs() <= 6);
    }

    fn low_res_barcode_gray(content: &str) -> (image::GrayImage, u32, u32, u32, u32) {
        let matrix = render_matrix(content, rxing::BarcodeFormat::CODE_128, 288, 60);
        let margin = 24u32;
        let width = matrix.width + margin * 2;
        let height = matrix.height + margin * 2;
        let mut gray = image::GrayImage::from_pixel(width, height, image::Luma([255]));
        for y in 0..matrix.height {
            for x in 0..matrix.width {
                if matrix.bits[(y * matrix.width + x) as usize] {
                    gray.put_pixel(margin + x, margin + y, image::Luma([0]));
                }
            }
        }
        let softened = image::imageops::blur(&gray, 0.3);
        let scaled_width = ((width as f32 * 0.65).round()) as u32;
        let scaled_height = ((height as f32 * 0.65).round()) as u32;
        let downscaled = image::imageops::resize(
            &softened,
            scaled_width,
            scaled_height,
            image::imageops::FilterType::Triangle,
        );
        let mut noisy = image::GrayImage::new(scaled_width, scaled_height);
        for y in 0..scaled_height {
            for x in 0..scaled_width {
                let hash = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663))
                    .wrapping_mul(2_654_435_761);
                let noise = (hash >> 24) as i32 % 21 - 10;
                let value = (55 + i32::from(downscaled.get_pixel(x, y)[0]) * 105 / 255 + noise)
                    .clamp(0, 200) as u8;
                noisy.put_pixel(x, y, image::Luma([value]));
            }
        }
        let scale_x =
            |value: u32| ((value as f32) * scaled_width as f32 / width as f32).round() as u32;
        let scale_y =
            |value: u32| ((value as f32) * scaled_height as f32 / height as f32).round() as u32;
        let (min_x, min_y, max_x, max_y) = black_bounds(&matrix);
        (
            noisy,
            scale_x(margin + min_x),
            scale_y(margin + min_y),
            scale_x(margin + max_x + 1),
            scale_y(margin + max_y + 1),
        )
    }

    #[test]
    fn low_res_barcode_decodes_after_upscale() {
        let content = "868833080360220";
        let (gray, left, top, right, bottom) = low_res_barcode_gray(content);
        assert!(scan_barcodes(&gray).is_empty());
        let codes = decode_barcodes(&gray);
        assert_eq!(codes.len(), 1, "codes: {codes:?}");
        assert_eq!(codes[0].content, content);
        let rect = codes[0].rect;
        assert!((i64::from(rect.origin.x) - i64::from(left)).abs() <= 5);
        assert!((i64::from(rect.origin.y) - i64::from(top)).abs() <= 5);
        assert!((rect.right() - i64::from(right)).abs() <= 5);
        assert!((rect.bottom() - i64::from(bottom)).abs() <= 5);
    }
}
