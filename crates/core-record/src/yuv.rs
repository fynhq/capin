pub fn nv12_len(width: u32, height: u32) -> usize {
    let luma = width as usize * height as usize;
    luma + luma / 2
}

pub fn bgra_to_nv12(
    src: &[u8],
    width: u32,
    height: u32,
    flip_vertical: bool,
    dst: &mut [u8],
) -> bool {
    let width = width as usize;
    let height = height as usize;
    if width == 0
        || height == 0
        || !width.is_multiple_of(2)
        || !height.is_multiple_of(2)
        || src.len() < width * height * 4
        || dst.len() < nv12_len(width as u32, height as u32)
    {
        return false;
    }

    let row_bytes = width * 4;
    let luma_len = width * height;
    let source_row = |row: usize| {
        let row = if flip_vertical { height - 1 - row } else { row };
        &src[row * row_bytes..(row + 1) * row_bytes]
    };

    for y in 0..height {
        let source = source_row(y);
        let target = &mut dst[y * width..(y + 1) * width];
        for (x, pixel) in source.as_chunks::<4>().0.iter().enumerate() {
            let blue = i32::from(pixel[0]);
            let green = i32::from(pixel[1]);
            let red = i32::from(pixel[2]);
            target[x] = (((47 * red + 157 * green + 16 * blue + 128) >> 8) + 16) as u8;
        }
    }

    let chroma = &mut dst[luma_len..];
    for block in 0..height / 2 {
        let top = source_row(block * 2);
        let bottom = source_row(block * 2 + 1);
        let target = &mut chroma[block * width..(block + 1) * width];
        for x in 0..width / 2 {
            let mut blue = 0;
            let mut green = 0;
            let mut red = 0;
            for source in [top, bottom] {
                for pixel in source[x * 8..x * 8 + 8].as_chunks::<4>().0 {
                    blue += i32::from(pixel[0]);
                    green += i32::from(pixel[1]);
                    red += i32::from(pixel[2]);
                }
            }
            target[x * 2] =
                (((-26 * red - 87 * green + 113 * blue + 512) >> 10) + 128).clamp(0, 255) as u8;
            target[x * 2 + 1] =
                (((112 * red - 102 * green - 10 * blue + 512) >> 10) + 128).clamp(0, 255) as u8;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, pixel: [u8; 4]) -> Vec<u8> {
        pixel
            .iter()
            .copied()
            .cycle()
            .take(width as usize * height as usize * 4)
            .collect()
    }

    #[test]
    fn nv12_layout_has_a_full_luma_plane_and_half_height_chroma() {
        assert_eq!(nv12_len(1920, 1080), 1920 * 1080 * 3 / 2);
        assert_eq!(nv12_len(2, 2), 6);
    }

    #[test]
    fn white_and_black_map_to_video_range_neutral_chroma() {
        let mut white = vec![0; nv12_len(2, 2)];
        assert!(bgra_to_nv12(
            &solid(2, 2, [255, 255, 255, 255]),
            2,
            2,
            false,
            &mut white
        ));
        assert_eq!(&white[..4], &[235, 235, 235, 235]);
        assert_eq!(&white[4..], &[128, 128]);

        let mut black = vec![0; nv12_len(2, 2)];
        assert!(bgra_to_nv12(
            &solid(2, 2, [0, 0, 0, 255]),
            2,
            2,
            false,
            &mut black
        ));
        assert_eq!(&black[..4], &[16, 16, 16, 16]);
        assert_eq!(&black[4..], &[128, 128]);
    }

    #[test]
    fn red_maps_to_bt709_limited_range() {
        let mut red = vec![0; nv12_len(2, 2)];
        assert!(bgra_to_nv12(
            &solid(2, 2, [0, 0, 255, 255]),
            2,
            2,
            false,
            &mut red
        ));
        assert_eq!(red[0], 63);
        assert_eq!(red[4], 102);
        assert_eq!(red[5], 240);
    }

    #[test]
    fn flip_vertical_orders_rows_from_the_bottom() {
        let mut source = Vec::new();
        source.extend_from_slice(&[255, 255, 255, 255, 255, 255, 255, 255]);
        source.extend_from_slice(&[0, 0, 0, 255, 0, 0, 0, 255]);

        let mut straight = vec![0; nv12_len(2, 2)];
        assert!(bgra_to_nv12(&source, 2, 2, false, &mut straight));
        assert_eq!(&straight[..2], &[235, 235]);
        assert_eq!(&straight[2..4], &[16, 16]);

        let mut flipped = vec![0; nv12_len(2, 2)];
        assert!(bgra_to_nv12(&source, 2, 2, true, &mut flipped));
        assert_eq!(&flipped[..2], &[16, 16]);
        assert_eq!(&flipped[2..4], &[235, 235]);
    }

    #[test]
    fn rejects_odd_sizes_and_short_buffers() {
        let mut dst = vec![0; nv12_len(2, 2)];
        assert!(!bgra_to_nv12(&[0; 16], 3, 2, false, &mut dst));
        assert!(!bgra_to_nv12(&[0; 8], 2, 2, false, &mut dst));
        assert!(!bgra_to_nv12(
            &solid(2, 2, [0, 0, 0, 255]),
            2,
            2,
            false,
            &mut dst[..4]
        ));
    }
}
