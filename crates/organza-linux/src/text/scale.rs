//! Scales the picture of an emoji to the size of its text.

/// How much each pixel of a row of `to` has of the pixels of a row of `from`: the first of them and their parts, which
/// add up to one. The parts fall from the middle of the pixel to those one pixel of the larger row away.
fn parts(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let step = from as f32 / to as f32;
    let reach = step.max(1.);
    let part = |at: usize| {
        let middle = (at as f32 + 0.5) * step;
        let first = (middle - reach).floor().max(0.) as usize;
        let end = ((middle + reach).ceil() as usize).min(from);
        let near = |i: usize| (1. - (i as f32 + 0.5 - middle).abs() / reach).max(0.);
        let all: Vec<f32> = (first..end).map(near).collect();
        let sum: f32 = all.iter().sum();
        (first, all.into_iter().map(|part| part / sum).collect())
    };
    (0..to).map(part).collect()
}

/// The premultiplied `pixels` of a picture of the size `from`, four bytes each, as one of the size `to`.
pub fn scaled(pixels: &[u8], from: [usize; 2], to: [usize; 2]) -> Vec<u8> {
    let [width, height] = from;
    if from == to || width == 0 || height == 0 {
        return pixels.to_vec();
    }
    // First every row to its new width, then every column to its new height.
    let columns = parts(width, to[0]);
    let mut rows: Vec<[f32; 4]> = Vec::with_capacity(to[0] * height);
    for row in pixels.as_chunks::<4>().0.chunks_exact(width) {
        rows.extend(
            columns.iter().map(|(first, parts)| sum(row[*first..].iter().map(|pixel| pixel.map(f32::from)).zip(parts))),
        );
    }
    let mut out = Vec::with_capacity(4 * to[0] * to[1]);
    for (first, parts) in parts(height, to[1]) {
        for x in 0..to[0] {
            let column = rows[first * to[0] + x..].iter().step_by(to[0]).copied();
            out.extend(sum(column.zip(&parts)).map(|channel| (channel + 0.5) as u8));
        }
    }
    out
}

/// The sum of pixels, each times its part.
fn sum<'a>(pixels: impl Iterator<Item = ([f32; 4], &'a f32)>) -> [f32; 4] {
    pixels.fold([0.; 4], |mut sum, (pixel, part)| {
        sum.iter_mut().zip(pixel).for_each(|(sum, channel)| *sum += channel * part);
        sum
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_of_one_colour_keeps_it_at_every_size() {
        let pixels = [10, 20, 30, 40].repeat(7 * 5);
        for to in [[7, 5], [1, 1], [3, 2], [14, 20], [6, 5]] {
            assert_eq!(scaled(&pixels, [7, 5], to), [10, 20, 30, 40].repeat(to[0] * to[1]), "{to:?}");
        }
    }

    #[test]
    fn half_the_size_is_the_mean_and_the_sides_stay_apart() {
        let [black, white] = [[0, 0, 0, 255], [255; 4]];
        let row = [[black; 8], [white; 8]].concat().concat();
        let small = scaled(&row.repeat(4), [16, 4], [8, 2]);
        let first: Vec<u8> = small.as_chunks::<4>().0[..8].iter().map(|pixel| pixel[0]).collect();
        assert_eq!((&first[..3], &first[5..]), (&[0; 3][..], &[255; 3][..]));
        assert!(first[3] < 64 && first[4] > 191 && first[3].abs_diff(255 - first[4]) <= 1, "{first:?}");
        assert!(small.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
    }
}
