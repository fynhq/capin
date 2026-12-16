use core_types::{PhysicalRect, PhysicalSize, RgbaFrame};
use tiny_skia::{Pixmap, Transform};

use crate::raster::rounded_rect_path;
use crate::{Annotation, Shape};

pub(crate) fn spotlight_holes(annotations: &[Annotation]) -> (Vec<(PhysicalRect, f32)>, u8) {
    let mut holes = Vec::new();
    let mut intensity = 0u8;
    for annotation in annotations {
        if let Shape::Spotlight(rect) = annotation.shape {
            intensity = intensity.max(annotation.style.spotlight_intensity);
            holes.push((rect, annotation.style.spotlight_radius));
        }
    }
    (holes, intensity)
}

fn clipped_spotlight_hole(rect: PhysicalRect, size: PhysicalSize) -> Option<PhysicalRect> {
    let image_width = i64::from(size.width);
    let image_height = i64::from(size.height);
    let left = i64::from(rect.origin.x).clamp(0, image_width);
    let top = i64::from(rect.origin.y).clamp(0, image_height);
    let right = rect.right().clamp(0, image_width);
    let bottom = rect.bottom().clamp(0, image_height);
    if right <= left || bottom <= top {
        return None;
    }
    Some(PhysicalRect::new(
        left as i32,
        top as i32,
        (right - left) as u32,
        (bottom - top) as u32,
    ))
}

fn spotlight_hole_coverage(size: PhysicalSize, holes: &[(PhysicalRect, f32)]) -> Option<Vec<u8>> {
    if size.width == 0 || size.height == 0 {
        return None;
    }
    let mut mask = tiny_skia::Mask::new(size.width, size.height)?;
    let mut filled = 0usize;
    for &(rect, radius) in holes {
        let Some(hole) = clipped_spotlight_hole(rect, size) else {
            continue;
        };
        let Ok(path) = rounded_rect_path(hole, radius) else {
            continue;
        };
        mask.fill_path(
            &path,
            tiny_skia::FillRule::Winding,
            true,
            Transform::identity(),
        );
        filled += 1;
    }
    (filled > 0).then(|| mask.data().to_vec())
}

fn spotlight_alpha(intensity: u8) -> u32 {
    u32::from(intensity.min(100)) * 255 / 100
}

pub fn spotlight_dim_frame(
    size: PhysicalSize,
    holes: &[(PhysicalRect, f32)],
    intensity: u8,
) -> Option<RgbaFrame> {
    let coverage = spotlight_hole_coverage(size, holes)?;
    let alpha = spotlight_alpha(intensity);
    let mut pixels = vec![0u8; size.width as usize * size.height as usize * 4];
    for (pixel, &hole) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(&coverage) {
        pixel[3] = ((alpha * u32::from(255 - hole) + 127) / 255) as u8;
    }
    RgbaFrame::from_pixels(size.width, size.height, pixels).ok()
}

pub(crate) fn draw_spotlight_layer(
    pixmap: &mut Pixmap,
    size: PhysicalSize,
    holes: &[(PhysicalRect, f32)],
    intensity: u8,
) {
    let Some(coverage) = spotlight_hole_coverage(size, holes) else {
        return;
    };
    let alpha = spotlight_alpha(intensity);
    if alpha == 0 {
        return;
    }
    let data = pixmap.data_mut().as_chunks_mut::<4>().0;
    for (pixel, &hole) in data.iter_mut().zip(&coverage) {
        let dim = (alpha * u32::from(255 - hole) + 127) / 255;
        if dim == 0 {
            continue;
        }
        let keep = 255 - dim;
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * keep + 127) / 255) as u8;
        }
        pixel[3] = (dim + (u32::from(pixel[3]) * keep + 127) / 255).min(255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use core_types::PhysicalSize;

    use super::*;
    use crate::{AnnotationDocument, AnnotationStyle, Shape, blur_previews, rasterize};

    fn pixel(frame: &RgbaFrame, x: u32, y: u32) -> [u8; 4] {
        frame.pixel(x, y).unwrap()
    }

    fn document(width: u32, height: u32) -> AnnotationDocument {
        AnnotationDocument::new(PhysicalSize::new(width, height))
    }

    fn white_frame(width: u32, height: u32) -> RgbaFrame {
        RgbaFrame::from_pixels(
            width,
            height,
            [255, 255, 255, 255].repeat((width * height) as usize),
        )
        .unwrap()
    }

    fn spotlight_rect(document: &mut AnnotationDocument, rect: PhysicalRect, intensity: u8) {
        document.add(
            Shape::Spotlight(rect),
            AnnotationStyle {
                spotlight_intensity: intensity,
                ..Default::default()
            },
        );
    }

    #[test]
    fn spotlight_dims_outside_and_keeps_the_hole_clear() {
        let frame = white_frame(60, 60);
        let mut document = document(60, 60);
        document.add(
            Shape::Spotlight(PhysicalRect::new(20, 20, 20, 20)),
            AnnotationStyle::default(),
        );
        let output = rasterize(&document, &frame).unwrap();
        let outside = pixel(&output, 5, 5);
        assert!(
            outside[0] < 180,
            "spotlight should dim the outside: {outside:?}"
        );
        assert_eq!(pixel(&output, 30, 30), [255, 255, 255, 255]);
    }

    #[test]
    fn spotlight_radius_rounds_the_hole_corners() {
        let frame = white_frame(60, 60);
        let mut rounded = document(60, 60);
        rounded.add(
            Shape::Spotlight(PhysicalRect::new(20, 20, 20, 20)),
            AnnotationStyle {
                spotlight_intensity: 100,
                spotlight_radius: 8.0,
                ..Default::default()
            },
        );
        let output = rasterize(&rounded, &frame).unwrap();
        assert!(pixel(&output, 21, 21)[0] < 100);
        assert_eq!(pixel(&output, 30, 30), [255, 255, 255, 255]);
        let mut square = document(60, 60);
        square.add(
            Shape::Spotlight(PhysicalRect::new(20, 20, 20, 20)),
            AnnotationStyle {
                spotlight_intensity: 100,
                ..Default::default()
            },
        );
        let output = rasterize(&square, &frame).unwrap();
        assert_eq!(pixel(&output, 21, 21), [255, 255, 255, 255]);
    }

    #[test]
    fn spotlight_intensity_controls_the_dim_level() {
        let frame = white_frame(60, 60);
        let outside_for = |intensity: u8| {
            let mut document = document(60, 60);
            document.add(
                Shape::Spotlight(PhysicalRect::new(20, 20, 20, 20)),
                AnnotationStyle {
                    spotlight_intensity: intensity,
                    ..Default::default()
                },
            );
            let output = rasterize(&document, &frame).unwrap();
            pixel(&output, 5, 5)[0]
        };

        assert!(
            outside_for(20) > outside_for(80),
            "higher intensity should dim the outside more"
        );
    }

    #[test]
    fn spotlights_share_one_dim_layer_without_dimming_each_other() {
        let frame = white_frame(80, 80);
        let single = {
            let mut document = document(80, 80);
            spotlight_rect(&mut document, PhysicalRect::new(10, 10, 20, 20), 40);
            rasterize(&document, &frame).unwrap()
        };
        let mut document = document(80, 80);
        spotlight_rect(&mut document, PhysicalRect::new(10, 10, 20, 20), 40);
        spotlight_rect(&mut document, PhysicalRect::new(50, 50, 20, 20), 40);
        let output = rasterize(&document, &frame).unwrap();
        assert_eq!(pixel(&output, 20, 20), [255, 255, 255, 255]);
        assert_eq!(pixel(&output, 60, 60), [255, 255, 255, 255]);
        assert_eq!(pixel(&output, 40, 40), pixel(&single, 40, 40));
        assert_eq!(pixel(&output, 5, 5), pixel(&single, 5, 5));
    }

    #[test]
    fn overlapping_spotlights_keep_the_union_clear() {
        let frame = white_frame(80, 80);
        let single = {
            let mut document = document(80, 80);
            spotlight_rect(&mut document, PhysicalRect::new(10, 10, 30, 30), 40);
            rasterize(&document, &frame).unwrap()
        };
        let mut document = document(80, 80);
        spotlight_rect(&mut document, PhysicalRect::new(10, 10, 30, 30), 40);
        spotlight_rect(&mut document, PhysicalRect::new(25, 25, 30, 30), 40);
        let output = rasterize(&document, &frame).unwrap();
        assert_eq!(pixel(&output, 15, 15), [255, 255, 255, 255]);
        assert_eq!(pixel(&output, 30, 30), [255, 255, 255, 255]);
        assert_eq!(pixel(&output, 50, 50), [255, 255, 255, 255]);
        assert_eq!(pixel(&output, 5, 5), pixel(&single, 5, 5));
    }

    #[test]
    fn multiple_spotlights_use_the_strongest_intensity() {
        let frame = white_frame(80, 80);
        let strongest = {
            let mut document = document(80, 80);
            spotlight_rect(&mut document, PhysicalRect::new(50, 50, 20, 20), 80);
            rasterize(&document, &frame).unwrap()
        };
        let mut document = document(80, 80);
        spotlight_rect(&mut document, PhysicalRect::new(10, 10, 20, 20), 20);
        spotlight_rect(&mut document, PhysicalRect::new(50, 50, 20, 20), 80);
        let output = rasterize(&document, &frame).unwrap();
        assert_eq!(pixel(&output, 5, 5), pixel(&strongest, 5, 5));
        assert_eq!(pixel(&output, 20, 20), [255, 255, 255, 255]);
        assert_eq!(pixel(&output, 60, 60), [255, 255, 255, 255]);
    }

    #[test]
    fn spotlight_dim_frame_matches_the_exported_dim_layer() {
        let frame = white_frame(80, 80);
        let mut document = document(80, 80);
        spotlight_rect(&mut document, PhysicalRect::new(10, 10, 30, 30), 40);
        spotlight_rect(&mut document, PhysicalRect::new(25, 25, 30, 30), 60);
        let output = rasterize(&document, &frame).unwrap();
        let (holes, intensity) = spotlight_holes(document.objects());
        let mask = spotlight_dim_frame(document.image_size(), &holes, intensity).unwrap();
        for (x, y) in [(5, 5), (30, 30), (50, 50), (75, 10), (12, 12)] {
            let dim = pixel(&mask, x, y)[3];
            assert_eq!(pixel(&output, x, y), [255 - dim, 255 - dim, 255 - dim, 255]);
        }
    }

    #[test]
    fn spotlight_layer_follows_the_topmost_spotlight_in_z_order() {
        let frame = white_frame(60, 60);
        let mut document = document(60, 60);
        spotlight_rect(&mut document, PhysicalRect::new(5, 5, 20, 20), 100);
        document.add(
            Shape::Rect(PhysicalRect::new(8, 8, 10, 10)),
            AnnotationStyle {
                color: 0xFF0000FF,
                filled: true,
                spotlight_intensity: 100,
                ..Default::default()
            },
        );
        spotlight_rect(&mut document, PhysicalRect::new(45, 45, 10, 10), 100);
        document.add(
            Shape::Rect(PhysicalRect::new(30, 20, 10, 10)),
            AnnotationStyle {
                color: 0x00FF00FF,
                filled: true,
                ..Default::default()
            },
        );
        let output = rasterize(&document, &frame).unwrap();
        assert_eq!(pixel(&output, 12, 12), [255, 0, 0, 255]);
        assert_eq!(pixel(&output, 35, 25), [0, 255, 0, 255]);
        assert_eq!(pixel(&output, 50, 50), [255, 255, 255, 255]);
        assert_eq!(pixel(&output, 2, 2), [0, 0, 0, 255]);
    }

    #[test]
    fn spotlight_layer_skips_when_every_hole_is_off_canvas() {
        let frame = white_frame(40, 40);
        let mut document = document(40, 40);
        spotlight_rect(&mut document, PhysicalRect::new(-50, -50, 10, 10), 60);
        let output = rasterize(&document, &frame).unwrap();
        assert_eq!(output.pixels(), frame.pixels());
    }

    #[test]
    fn blur_preview_includes_the_spotlight_layer_below_it() {
        let frame = white_frame(40, 40);
        let mut document = document(40, 40);
        spotlight_rect(&mut document, PhysicalRect::new(2, 2, 8, 8), 100);
        document.add(
            Shape::Blur(PhysicalRect::new(20, 20, 10, 10)),
            AnnotationStyle {
                blur_radius: 4,
                ..Default::default()
            },
        );
        let output = rasterize(&document, &frame).unwrap();
        let previews = blur_previews(&document, &frame).unwrap();
        assert_eq!(previews.len(), 1);
        let preview = &previews[0];
        for dy in 0..preview.rect.size.height {
            for dx in 0..preview.rect.size.width {
                assert_eq!(
                    pixel(&preview.frame, dx, dy),
                    pixel(
                        &output,
                        preview.rect.origin.x as u32 + dx,
                        preview.rect.origin.y as u32 + dy
                    )
                );
            }
        }
    }
}
