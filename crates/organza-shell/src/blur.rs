//! A blurred backdrop: the passes that blur what a frame has drawn so far, and what they mean for the damage.
//!
//! A renderer meets a call with a [`DrawItem::blur`] and a `len` of 0. It copies the pixels of [`Blur::region`]
//! from its target to the corner of the first of two textures, runs [`Blur::steps`], each of which reads one of the two and
//! writes the other, and goes on with the plan. The next call with a `blur` draws the picture.
//!
//! A wide Gaussian reads many pixels. So the picture is first made half as large, as often as it takes until 2 to 4
//! of its pixels are one standard deviation. There a blur along each axis reads 13 places at most, whatever the radius, and
//! of few pixels. Making it smaller and larger again blurs as well, and the Gaussian is narrower by that much, so
//! that a radius that is animated looks even where the number of halvings changes.
//!
//! Past the edges of the region the picture goes on as in a mirror, as it does in a browser. So a blur depends only on
//! the pixels in its region, and nothing beside it bleeds in.

use organza::Ui;
use organza::scene::DrawItem;

use crate::calls::{device_clip, meet};
use crate::damage::Px;

/// The numbers that the shader of a step gets, in groups of four:
///
/// - the size of the part of the texture that it reads, how many of its pixels one of the written is wide, and how many
///   pairs of places are read besides the middle;
/// - the axis it blurs along, and the weight of the middle;
/// - six pairs: how far from the middle the two places of the pair are, and the weight of each.
pub type StepNumbers = [[f32; 4]; 5];

/// The most pairs that a step reads.
const PAIRS: usize = 6;
/// The most times that a picture is made half as large.
const HALVINGS: usize = 8;

/// One pass of a blur. It fills a rectangle at the corner of its target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// The width and the height of what it fills.
    pub to: (u32, u32),
    /// What its shader gets.
    pub numbers: StepNumbers,
}

impl Step {
    /// Copies the first `size` pixels, as they are.
    pub fn copy(size: (u32, u32)) -> Step {
        Step::new(size, size, 1., [0.; 2], &Kernel::NONE)
    }

    fn new(from: (u32, u32), to: (u32, u32), ratio: f32, axis: [f32; 2], kernel: &Kernel) -> Step {
        let mut numbers = [[0.; 4]; 5];
        numbers[0] = [from.0 as f32, from.1 as f32, ratio, kernel.pairs as f32];
        numbers[1] = [axis[0], axis[1], kernel.middle, 0.];
        for (group, pairs) in numbers[2..].iter_mut().zip(kernel.places.as_chunks::<2>().0) {
            *group = [pairs[0][0], pairs[0][1], pairs[1][0], pairs[1][1]];
        }
        Step { to, numbers }
    }
}

/// A blur of a part of the target.
#[derive(Clone, Debug)]
pub struct Blur {
    /// The pixels that are blurred.
    pub region: Px,
    steps: [Step; HALVINGS + 2],
    count: usize,
    /// How many pixels of the target one of the blurred picture is wide.
    factor: u32,
}

/// The least sizes of the two textures that blurs need, as width and height.
pub type Sizes = [(u32, u32); 2];

impl Blur {
    /// The blur of `region` by a Gaussian whose standard deviation is `sigma` device pixels.
    pub fn new(region: Px, sigma: f32) -> Blur {
        let mut blur = Blur { region, steps: Default::default(), count: 0, factor: 1 };
        // Past this the smallest picture would need more than its pairs.
        let sigma = sigma.clamp(0., 4. * (1 << HALVINGS) as f32);
        let mut size = (region.2, region.3);
        while sigma / blur.factor as f32 >= 4. && blur.count < HALVINGS {
            let to = (size.0.div_ceil(2), size.1.div_ceil(2));
            blur.push(size, to, 2., [0.; 2], &Kernel::NONE);
            (size, blur.factor) = (to, 2 * blur.factor);
        }
        let factor = blur.factor as f32;
        // The variances of blurs add up: that of a box of two pixels at each halving, and that of reading the small
        // picture between its pixels.
        let from_halvings = (factor * factor - 1.) / 12.;
        let from_reading = if blur.factor > 1 { factor * factor / 6. } else { 0. };
        let left = (sigma * sigma - from_halvings - from_reading).max(0.).sqrt() / factor;
        let kernel = Kernel::new(left);
        blur.push(size, size, 1., [1., 0.], &kernel);
        // One pixel more, for what is read between the last one and the next.
        let more = u32::from(blur.factor > 1);
        blur.push(size, (size.0 + more, size.1 + more), 1., [0., 1.], &kernel);
        blur
    }

    /// The blur that `item` asks for, on a target of `size` device pixels. `None` when it asks for none.
    pub fn of(item: &DrawItem, scale: f32, size: (usize, usize)) -> Option<Blur> {
        let radius = item.blur.filter(|_| item.len == 0)?;
        Some(Blur::new(device_clip(item.clip, scale, size)?, radius * scale))
    }

    fn push(&mut self, from: (u32, u32), to: (u32, u32), ratio: f32, axis: [f32; 2], kernel: &Kernel) {
        self.steps[self.count] = Step::new(from, to, ratio, axis, kernel);
        self.count += 1;
    }

    /// The passes, in order. The first reads the texture 0, into which the region was copied, and writes the texture
    /// 1. The next reads that and writes the first, and so on.
    pub fn steps(&self) -> &[Step] {
        &self.steps[..self.count]
    }

    /// Which of the two textures holds the blurred picture after the last step.
    pub fn result(&self) -> usize {
        self.count % 2
    }

    /// Where the blurred picture lies on the target: the pixel of its corner, and how many of
    /// its pixels one of the target is wide.
    pub fn place(&self) -> [f32; 3] {
        [self.region.0 as f32, self.region.1 as f32, 1. / self.factor as f32]
    }

    /// The least sizes of the two textures.
    pub fn sizes(&self) -> Sizes {
        let mut sizes = [(self.region.2, self.region.3), (1, 1)];
        for (index, step) in self.steps().iter().enumerate() {
            sizes[(index + 1) % 2] = larger(sizes[(index + 1) % 2], step.to);
        }
        sizes
    }
}

fn larger(a: (u32, u32), b: (u32, u32)) -> (u32, u32) {
    (a.0.max(b.0), a.1.max(b.1))
}

/// The weights of a Gaussian, in pairs of pixels that one linear read adds up.
struct Kernel {
    middle: f32,
    pairs: usize,
    places: [[f32; 2]; PAIRS],
}

impl Kernel {
    /// The pixel in the middle alone.
    const NONE: Kernel = Kernel { middle: 1., pairs: 0, places: [[0.; 2]; PAIRS] };

    /// Of a standard deviation of `sigma` pixels, which is 4 at most.
    fn new(sigma: f32) -> Kernel {
        if sigma < 0.05 {
            return Kernel::NONE;
        }
        let reach = ((3. * sigma).ceil() as usize).min(2 * PAIRS);
        let weight = |at: usize| if at > reach { 0. } else { (-((at * at) as f32) / (2. * sigma * sigma)).exp() };
        let sum = 1. + 2. * (1..=reach).map(weight).sum::<f32>();
        let mut kernel = Kernel { middle: 1. / sum, pairs: reach.div_ceil(2), places: [[0.; 2]; PAIRS] };
        for (index, place) in kernel.places.iter_mut().enumerate().take(kernel.pairs) {
            let (near, far) = (2 * index + 1, 2 * index + 2);
            let both = weight(near) + weight(far);
            *place = [near as f32 + weight(far) / both.max(f32::MIN_POSITIVE), both / sum];
        }
        kernel
    }
}

/// The least sizes of the two textures for every blur of `plan`, on a target of `size` device pixels. `None`: it has none.
pub fn sizes(plan: &[DrawItem], scale: f32, size: (usize, usize)) -> Option<Sizes> {
    let all = plan.iter().filter_map(|item| Blur::of(item, scale, size)).map(|blur| blur.sizes());
    all.reduce(|a, b| [larger(a[0], b[0]), larger(a[1], b[1])])
}

/// The size to give a texture that needs `least`, on a target of `target` device pixels: with some to spare, as a box
/// that grows would need another one in each frame.
pub fn room(least: (u32, u32), target: (usize, usize)) -> (u32, u32) {
    let side = |least: u32, target: usize| least.next_multiple_of(64).min(target as u32).max(least);
    (side(least.0, target.0), side(least.1, target.1))
}

/// Whether a texture of the size `held` still does for one that needs `least`: it is large enough, and not far too large.
pub fn fits(held: (u32, u32), least: (u32, u32)) -> bool {
    let area = |(w, h): (u32, u32)| u64::from(w) * u64::from(h);
    held.0 >= least.0 && held.1 >= least.1 && area(held) <= 4 * area(least) + (128 * 128)
}

/// Whether the plan has a blur.
pub fn any(plan: &[DrawItem]) -> bool {
    plan.iter().any(|item| item.blur.is_some())
}

/// Grows `rects`, the pixels of a frame that are drawn anew, so that each blur is drawn whole or not at all. Any
/// pixel of its region changes all of the blur around it, and it is made from what is behind the box alone: the last
/// frame also has there what is drawn over it. True when they grew.
pub fn grow(rects: &mut Vec<Px>, ui: &Ui, size: (usize, usize)) -> bool {
    if rects.is_empty() || !any(ui.plan()) {
        return false;
    }
    let mut grew = false;
    loop {
        let mut again = false;
        for item in ui.plan().iter().filter(|item| item.blur.is_some() && item.len == 0) {
            let Some(region) = device_clip(item.clip, ui.scale(), size) else { continue };
            if !rects.iter().any(|rect| meet(*rect, region).is_some() && !holds(rect, &region)) {
                continue;
            }
            // One rectangle takes the region and all that reach into it.
            let mut all = region;
            rects.retain(|rect| {
                let apart = meet(*rect, region).is_none();
                if !apart {
                    all = around(all, *rect);
                }
                apart
            });
            rects.push(all);
            (grew, again) = (true, true);
        }
        if !again {
            return grew;
        }
    }
}

fn holds(a: &Px, b: &Px) -> bool {
    meet(*a, *b) == Some(*b)
}

fn around(a: Px, b: Px) -> Px {
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    (x, y, (a.0 + a.2).max(b.0 + b.2) - x, (a.1 + a.3).max(b.1 + b.3) - y)
}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{div, rgb, size};

    use super::*;

    /// What the steps make of `row`, whose pixels are repeated down to `height`: as the shader does, with every number.
    fn run(row: &[f32], height: u32, sigma: f32) -> Vec<f32> {
        let width = row.len() as u32;
        let blur = Blur::new((0, 0, width, height), sigma);
        let mut from: Vec<Vec<f32>> = vec![row.to_vec(); height as usize];
        for step in blur.steps() {
            let [[w, h, ratio, pairs], [dx, dy, middle, _], ..] = step.numbers;
            let fold = |at: f32, size: f32| {
                let at = at.abs();
                (size - (size - at).abs()).clamp(0.5, size - 0.5)
            };
            let read = |x: f32, y: f32| {
                let (x, y) = (fold(x, w) - 0.5, fold(y, h) - 0.5);
                let at = |x: f32, y: f32| from[(y as usize).min(h as usize - 1)][(x as usize).min(w as usize - 1)];
                let (fx, fy) = (x.fract(), y.fract());
                let line = |y: f32| at(x, y) * (1. - fx) + at(x + 1., y) * fx;
                line(y) * (1. - fy) + line(y + 1.) * fy
            };
            let places: Vec<[f32; 2]> = step.numbers[2..].as_flattened().as_chunks().0.to_vec();
            let to = |x: u32, y: u32| {
                let (x, y) = ((x as f32 + 0.5) * ratio, (y as f32 + 0.5) * ratio);
                let pair =
                    |[o, weight]: [f32; 2]| (read(x + dx * o, y + dy * o) + read(x - dx * o, y - dy * o)) * weight;
                read(x, y) * middle + places.iter().take(pairs as usize).copied().map(pair).sum::<f32>()
            };
            from = (0..step.to.1).map(|y| (0..step.to.0).map(|x| to(x, y)).collect()).collect();
        }
        let [_, _, per] = blur.place();
        let middle = &from[from.len() / 2];
        let read = |x: u32| {
            let at = ((x as f32 + 0.5) * per - 0.5).max(0.);
            let next = middle[(at as usize + 1).min(middle.len() - 1)];
            middle[at as usize] * (1. - at.fract()) + next * at.fract()
        };
        (0..width).map(read).collect()
    }

    /// The mean and the standard deviation of the places of `weights`.
    fn spread(weights: &[f32]) -> (f32, f32) {
        let sum: f32 = weights.iter().sum();
        let mean = weights.iter().enumerate().map(|(x, w)| x as f32 * w).sum::<f32>() / sum;
        let variance = weights.iter().enumerate().map(|(x, w)| (x as f32 - mean).powi(2) * w).sum::<f32>() / sum;
        (mean, variance.sqrt())
    }

    #[test]
    fn a_line_spreads_as_far_as_the_radius_says_at_every_size() {
        for sigma in [1_f32, 2., 3.9, 4., 6., 7.9, 8.1, 16., 24.] {
            let reach = (5. * sigma).ceil() as usize + 32;
            // Four pixels wide, so that it does not matter where the halvings cut.
            let mut row = vec![0.; 2 * reach];
            row[reach - 2..reach + 2].fill(1.);
            let blurred = run(&row, 8, sigma);
            let (mean, wide) = spread(&blurred);
            let expected = (sigma * sigma + 1.25).sqrt();
            assert!((mean - (reach as f32 - 0.5)).abs() < 0.3, "sigma {sigma}: the middle moved to {mean} of {reach}");
            assert!((wide / expected - 1.).abs() < 0.04, "sigma {sigma}: {wide} and not {expected}");
            assert!((blurred.iter().sum::<f32>() - 4.).abs() < 0.05, "sigma {sigma}: light is lost or made");
        }
    }

    #[test]
    fn a_radius_that_grows_never_jumps() {
        let row: Vec<f32> = (0..160).map(|x| if (x / 20) % 2 == 0 { 0. } else { 1. }).collect();
        let mut last = run(&row, 4, 0.);
        assert_eq!(last, row, "no radius changes no pixel");
        for step in 1..200 {
            let next = run(&row, 4, step as f32 * 0.1);
            let most = last.iter().zip(&next).map(|(a, b)| (a - b).abs()).fold(0., f32::max);
            assert!(most < 0.08, "from {} to {}: {most}", (step - 1) as f32 * 0.1, step as f32 * 0.1);
            last = next;
        }
    }

    #[test]
    fn one_colour_stays_as_it_is_up_to_the_edges() {
        for (width, sigma) in [(1, 30.), (3, 2.), (37, 9.), (64, 500.), (201, 5000.)] {
            let blurred = run(&vec![0.7; width], 5, sigma);
            assert!(blurred.iter().all(|v| (v - 0.7).abs() < 1e-3), "{width} wide at {sigma}: {blurred:?}");
        }
    }

    #[test]
    fn the_textures_hold_what_every_step_writes() {
        for (region, sigma) in
            [((3, 4, 1280, 820), 32.), ((0, 0, 1, 1), 100.), ((9, 9, 41, 7), 1.), ((0, 0, 65, 65), 4.)]
        {
            let blur = Blur::new(region, sigma);
            let sizes = blur.sizes();
            assert!(sizes[0].0 >= region.2 && sizes[0].1 >= region.3);
            for (index, step) in blur.steps().iter().enumerate() {
                let into = sizes[(index + 1) % 2];
                assert!(step.to.0 <= into.0 && step.to.1 <= into.1, "{region:?} at {sigma}");
            }
        }
        // A blur of the whole window takes a small second texture.
        assert_eq!(Blur::new((0, 0, 1280, 820), 32.).sizes(), [(1280, 820), (640, 410)]);
        assert_eq!(room((641, 100), (1280, 820)), (704, 128));
        assert_eq!(room((1280, 820), (1280, 820)), (1280, 820));
        assert!(fits((704, 128), (650, 90)) && !fits((704, 128), (705, 90)) && !fits((1280, 820), (100, 100)));
    }

    #[test]
    fn a_change_that_reaches_into_a_blur_draws_all_of_it() {
        let glass = |left: f32| div().absolute().left(left).top(0.).w(50.).h(50.).backdrop_blur(4.);
        let page = div().size_full().bg(rgb(0xffffff)).child(glass(0.)).child(glass(40.)).child(glass(200.));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(300., 100.), 1., page);
        ui.prepare();
        let grown = |rects: &[Px]| {
            let mut rects = rects.to_vec();
            let grew = grow(&mut rects, &ui, (300, 100));
            (grew, rects)
        };
        assert_eq!(grown(&[(120, 0, 10, 10)]), (false, vec![(120, 0, 10, 10)]), "beside them");
        assert_eq!(grown(&[]), (false, vec![]));
        assert_eq!(grown(&[(210, 60, 5, 5), (45, 45, 20, 20)]).1, [(210, 60, 5, 5), (0, 0, 90, 65)], "two that meet");
        assert_eq!(grown(&[(0, 0, 300, 100)]), (false, vec![(0, 0, 300, 100)]), "both are whole already");
    }
}
