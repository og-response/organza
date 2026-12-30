//! The displays of the server, and how large the user wants things on them.

use std::io;

use super::Wire;
use super::wire::{Extension, Request, i16_at, u8_at, u16_at, u32_at, u32s};

/// How many dots an inch has where a point is a pixel.
const PLAIN_DPI: f64 = 96.;

/// A display, in pixels of the whole desktop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub place: (i32, i32),
    pub size: (i32, i32),
    /// How many frames it shows in a second.
    pub rate: Option<f32>,
}

impl Screen {
    fn has(&self, (x, y): (i32, i32)) -> bool {
        let within = |at: i32, start: i32, length: i32| (start..start + length).contains(&at);
        within(x, self.place.0, self.size.0) && within(y, self.place.1, self.size.1)
    }
}

/// How many frames a second a mode of RandR has, from its record.
fn rate(mode: &[u8]) -> Option<f32> {
    const INTERLACED: u32 = 0x10;
    const DOUBLED: u32 = 0x20;
    let dots = f64::from(u32_at(mode, 8));
    let (across, mut down) = (f64::from(u16_at(mode, 16)), f64::from(u16_at(mode, 24)));
    let flags = u32_at(mode, 28);
    if flags & INTERLACED != 0 {
        down /= 2.;
    }
    if flags & DOUBLED != 0 {
        down *= 2.;
    }
    (dots > 0. && across * down > 0.).then_some((dots / (across * down)) as f32)
}

/// The displays, by the extension RandR.
pub struct Screens {
    pub extension: Option<Extension>,
    list: Vec<Screen>,
}

impl Screens {
    /// Finds the displays, and asks to hear of changes.
    pub fn new(wire: &mut Wire) -> io::Result<Screens> {
        const QUERY_VERSION: u8 = 0;
        const SELECT_INPUT: u8 = 4;
        const SCREENS_AND_DISPLAYS: u16 = 1 | 2;
        let mut extension = wire.extension("RANDR")?;
        if let Some(own) = extension {
            let version = wire.ask(Request::new(own.major, QUERY_VERSION).u32(1).u32(3))?.unwrap_or_default();
            extension = (u32_at(&version, 8) == 1 && u32_at(&version, 12) >= 3).then_some(own);
        }
        if let Some(own) = extension {
            wire.send(Request::new(own.major, SELECT_INPUT).u32(wire.setup.root).u16(SCREENS_AND_DISPLAYS).u16(0));
        }
        let mut screens = Screens { extension, list: Vec::new() };
        screens.find(wire)?;
        Ok(screens)
    }

    /// Looks for the displays again.
    pub fn find(&mut self, wire: &mut Wire) -> io::Result<()> {
        const GET_RESOURCES: u8 = 25;
        const GET_CONTROLLER: u8 = 20;
        self.list.clear();
        let Some(own) = self.extension else { return Ok(()) };
        let Some(all) = wire.ask(Request::new(own.major, GET_RESOURCES).u32(wire.setup.root))? else { return Ok(()) };
        let time = u32_at(&all, 12);
        let [controllers, outputs, modes] = [16, 18, 20].map(|at| usize::from(u16_at(&all, at)));
        let from = |at: usize| all.get(at..).unwrap_or_default();
        let modes = from(32 + (controllers + outputs) * 4).as_chunks::<32>().0.iter().take(modes);
        let asked: Vec<_> = u32s(from(32))
            .take(controllers)
            .map(|id| wire.start(Request::new(own.major, GET_CONTROLLER).u32(id).u32(time)))
            .collect();
        for asked in &asked {
            let Some(found) = wire.answer(asked)? else { continue };
            let (mode, size) = (u32_at(&found, 20), (u16_at(&found, 16).into(), u16_at(&found, 18).into()));
            if mode != 0 && u8_at(&found, 1) == 0 {
                let rate = modes.clone().find(|own| u32_at(*own, 0) == mode).and_then(|mode| rate(mode));
                self.list.push(Screen { place: (i16_at(&found, 12).into(), i16_at(&found, 14).into()), size, rate });
            }
        }
        Ok(())
    }

    /// The display that shows the pixel `at`, or else the first one.
    pub fn at(&self, at: (i32, i32)) -> Option<&Screen> {
        self.list.iter().find(|screen| screen.has(at)).or(self.list.first())
    }
}

/// The scale in the resources of the user: lines such as `Xft.dpi: 192`.
pub fn scale(resources: &str) -> f64 {
    let dpi = resources.lines().find_map(|line| line.strip_prefix("Xft.dpi")?.trim_start().strip_prefix(':'));
    let dpi = dpi.and_then(|dpi| dpi.trim().parse::<f64>().ok()).filter(|dpi| (24. ..=1536.).contains(dpi));
    dpi.map_or(1., |dpi| dpi / PLAIN_DPI)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_says_how_many_frames_a_second_it_has() {
        let mode = |dots: u32, across: u16, down: u16, flags: u32| {
            let mut mode = [0; 32];
            mode[8..12].copy_from_slice(&dots.to_ne_bytes());
            mode[16..18].copy_from_slice(&across.to_ne_bytes());
            mode[24..26].copy_from_slice(&down.to_ne_bytes());
            mode[28..].copy_from_slice(&flags.to_ne_bytes());
            rate(&mode)
        };
        assert_eq!(mode(148_500_000, 2200, 1125, 0), Some(60.));
        assert_eq!(mode(74_250_000, 2200, 1125, 0x10), Some(60.));
        assert_eq!(mode(0, 2200, 1125, 0), None);
    }

    #[test]
    fn the_scale_is_what_the_user_set() {
        assert_eq!(scale("*color0:\t#000\nXft.dpi:\t144\nXft.hinting: 1\n"), 1.5);
        assert_eq!(scale("Xft.dpi: 0"), 1.);
        assert_eq!(scale(""), 1.);
    }
}
