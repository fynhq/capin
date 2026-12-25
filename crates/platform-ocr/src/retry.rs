use image::GrayImage;

pub(crate) fn upscale_bicubic(gray: &GrayImage, factor: u32) -> GrayImage {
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
    let mut upscaled = GrayImage::new(target_width as u32, target_height as u32);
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

pub(crate) fn integral_image(gray: &GrayImage) -> Vec<u32> {
    let width = gray.width() as usize;
    let height = gray.height() as usize;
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
    integral
}

pub(crate) fn local_mean_threshold(
    gray: &GrayImage,
    integral: &[u32],
    window: u32,
    delta: i32,
) -> GrayImage {
    let width = gray.width() as usize;
    let height = gray.height() as usize;
    if width == 0 || height == 0 {
        return gray.clone();
    }
    let stride = width + 1;
    debug_assert_eq!(integral.len(), stride * (height + 1));
    let half = (window / 2) as i32;
    let source = gray.as_raw();
    let mut binary = GrayImage::new(gray.width(), gray.height());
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
