pub(super) fn reduce(
    source: [usize; 2],
    target: [usize; 2],
    pixel: impl Fn(usize, usize) -> [u8; 4],
    output: &mut [u8],
    sample_limit: usize,
) {
    let [width, height] = target;
    let [raw_width, raw_height] = source;
    for y in 0..height {
        let top = y * raw_height / height;
        let bottom = (y + 1) * raw_height / height;
        let dy = (bottom - top).div_ceil(sample_limit);
        for x in 0..width {
            let left = x * raw_width / width;
            let right = (x + 1) * raw_width / width;
            let start = (y * width + x) * 4;
            let cell = &mut output[start..start + 4];
            if right - left == 1 && bottom - top == 1 {
                cell.copy_from_slice(&pixel(left, top));
                continue;
            }
            let dx = (right - left).div_ceil(sample_limit);
            let mut color = [0u64; 3];
            let mut alpha = 0u64;
            let mut count = 0u64;
            for sy in (top + dy / 2..bottom).step_by(dy) {
                for sx in (left + dx / 2..right).step_by(dx) {
                    let rgba = pixel(sx, sy);
                    let a = u64::from(rgba[3]);
                    for c in 0..3 {
                        color[c] += u64::from(rgba[c]) * a;
                    }
                    alpha += a;
                    count += 1;
                }
            }
            for c in 0..3 {
                cell[c] = ((color[c] + alpha / 2) / alpha.max(1)) as u8;
            }
            cell[3] = ((alpha + count / 2) / count) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_icons_keep_translucent_details_and_discard_empty_rgb() {
        let mut output = [0; 8];
        reduce(
            [4, 2],
            [2, 1],
            |x, y| match (x, y) {
                (0, 0) => [255, 0, 0, 240],
                (1, 1) => [0, 255, 0, 80],
                _ => [0, 0, 255, 0],
            },
            &mut output,
            8,
        );
        assert_eq!(output, [191, 64, 0, 80, 0, 0, 0, 0]);
    }

    #[test]
    fn a_tiny_target_samples_a_bounded_number_of_source_pixels() {
        use core::cell::Cell;
        let samples = Cell::new(0);
        let mut output = [0; 4];
        reduce(
            [420, 380],
            [1, 1],
            |_, _| {
                samples.set(samples.get() + 1);
                [32, 45, 63, 255]
            },
            &mut output,
            8,
        );
        assert_eq!(output, [32, 45, 63, 255]);
        assert!(samples.get() <= 64);
    }
}
