//! What the server and the app agree on: how an app is told to take requests, and which of its lines are answers.
//! The requests come by its standard input and the answers go by its standard output, so nobody else can use it.

/// The environment variable that has an app take requests: `headless`, or `window` for one with its window.
pub const DRIVE: &str = "ORGANZA_DRIVE";
/// The one with the size of the page of a headless app, such as `800x600`, with two pixels to a point `800x600@2`, or
/// only that: `@2`.
pub const SIZE: &str = "ORGANZA_DRIVE_SIZE";
/// What an answer starts with. All else that the app prints is its own.
pub const MARK: &str = "\u{1}organza ";
/// The field of the first line of an app, before all answers. One that comes later is of an app that started again by
/// itself, as `organza-reload` has it: its elements have new names, and what it was asked before is lost.
pub const STARTS: &str = "starts";

/// The width and height, if they are there, and the scale in `800x600@2`.
pub fn size(text: &str) -> Option<(Option<(f64, f64)>, f64)> {
    let (size, scale) = text.split_once('@').unwrap_or((text, "1"));
    let scale = scale.parse::<f64>().ok().filter(|scale| (0.1..=10.).contains(scale))?;
    if size.is_empty() && text.contains('@') {
        return Some((None, scale));
    }
    let (width, height) = size.split_once('x')?;
    let side = |text: &str| text.parse::<f64>().ok().filter(|side| *side >= 1. && side * scale <= 16_384.);
    Some((Some((side(width)?, side(height)?)), scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_read_with_and_without_its_scale() {
        assert_eq!(size("800x600"), Some((Some((800., 600.)), 1.)));
        assert_eq!(size("400x300.5@2"), Some((Some((400., 300.5)), 2.)));
        assert_eq!(size("@1.5"), Some((None, 1.5)));
        for wrong in ["", "@", "800", "800x", "0x5", "800x600@0", "800x600@", "axb", "-5x-5@-1", "NaNx5", "99999x5"] {
            assert_eq!(size(wrong), None, "{wrong}");
        }
    }
}
