//! A small map that follows a way.

use organza::{Canvas, Color, El, Point, Rect, Role, canvas, point, rgb};

use super::grip::{Gauge, Reach};
use super::{dot, marker};
use crate::{Theme, Value};

/// The height of a map that the app does not size.
const HEIGHT: f32 = 180.;
/// The width of the way, and the size of the arrow on it.
const WAY: f32 = 7.;
const ARROW: f32 = 9.;
/// The colour of water, of which a little is in the surface colour.
const WATER: u32 = 0x4a90e2;
/// How the map fades out at its edges: how far, in how many steps, and the opacity of one.
const FADE: f32 = 26.;
const STEPS: usize = 16;
const SHEET: f32 = 0.17;
/// How far the arrow is from the foot of the map, as a share of its height.
const LOW: f32 = 0.62;

/// What a [`Theme::route_map`] draws, in logical pixels on a plane of the app's own, whose y goes down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoutePlan {
    /// The streets, each as the points that it goes through and its width.
    pub streets: Vec<(Vec<Point>, f32)>,
    /// Parks and other green places.
    pub parks: Vec<Rect>,
    /// Rivers and lakes, each as the points that it goes through and its width.
    pub water: Vec<(Vec<Point>, f32)>,
    /// The way, from its start to its end.
    pub route: Vec<Point>,
}

/// How far along `route` the share `share` of its length is: the number of the part, the place, and the direction there.
fn along(route: &[Point], share: f32) -> Option<(usize, Point, Point)> {
    let long = |pair: &[Point]| (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
    let mut left = route.windows(2).map(long).sum::<f32>() * super::unit(share);
    let last = route.windows(2).rposition(|pair| long(pair) > 0.)?;
    for (i, pair) in route.windows(2).enumerate() {
        let length = long(pair);
        if length > 0. && (left <= length || i == last) {
            let t = (left / length).min(1.);
            let way = point((pair[1].x - pair[0].x) / length, (pair[1].y - pair[0].y) / length);
            return Some((i, point(pair[0].x + way.x * length * t, pair[0].y + way.y * length * t), way));
        }
        left -= length;
    }
    None
}

/// The direction at `share`, which turns before a corner and not at it.
fn heading(route: &[Point], share: f32) -> Point {
    const AROUND: f32 = 0.03;
    let sum = (-3..=3)
        .filter_map(|i| along(route, share + i as f32 / 3. * AROUND))
        .fold(point(0., 0.), |sum, (_, _, way)| point(sum.x + way.x, sum.y + way.y));
    let long = sum.x.hypot(sum.y);
    if long > 0. { point(sum.x / long, sum.y / long) } else { point(0., -1.) }
}

/// The colours of a map.
struct Inks {
    street: Color,
    park: Color,
    water: Color,
    way: Color,
    past: Color,
    behind: Color,
}

fn paint(c: &mut Canvas, plan: &RoutePlan, share: f32, inks: &Inks) {
    let Some((part, at, _)) = along(&plan.route, share) else { return };
    let (w, h) = (c.size.w, c.size.h);
    let on = |p: &Point| point(p.x - at.x + w / 2., p.y - at.y + h * LOW);
    let line = |points: &[Point]| points.iter().map(on).collect::<Vec<Point>>();
    for park in &plan.parks {
        let corner = on(&point(park.x, park.y));
        c.rounded_rect(Rect::new(corner.x, corner.y, park.w, park.h), organza::Corners::all(8.), inks.park);
    }
    for (strokes, ink) in [(&plan.water, inks.water), (&plan.streets, inks.street)] {
        for (points, width) in strokes {
            c.polyline(&line(points), *width, ink);
        }
    }
    let here = on(&at);
    let mut past = line(&plan.route[..=part]);
    past.push(here);
    let mut ahead = vec![here];
    ahead.extend(line(&plan.route[part + 1..]));
    c.polyline(&past, WAY, inks.past);
    c.polyline(&ahead, WAY, inks.way);
    if let Some(end) = plan.route.last().map(on) {
        dot(c, end, WAY * 1.1, inks.way);
        dot(c, end, WAY * 0.5, inks.behind);
    }
    marker(c, here, ARROW * 1.4, inks.way, inks.behind);
    let way = heading(&plan.route, share);
    let tip = |ahead: f32, aside: f32| {
        point(here.x + (way.x * ahead - way.y * aside) * ARROW, here.y + (way.y * ahead + way.x * aside) * ARROW)
    };
    for side in [-0.62, 0.62] {
        c.triangle(tip(0.85, 0.), tip(-0.6, side), tip(-0.25, 0.), inks.behind);
    }
    // The edges fade out under sheets of the surface colour, of which most lie at the outermost.
    for step in 0..=STEPS {
        let deep = if step == 0 { 1.5 } else { FADE * step as f32 / STEPS as f32 };
        let ink = inks.behind.opacity(if step == 0 { 1. } else { SHEET });
        c.rect(Rect::new(0., 0., w, deep), ink);
        c.rect(Rect::new(0., h - deep, w, deep), ink);
        c.rect(Rect::new(0., 0., deep, h), ink);
        c.rect(Rect::new(w - deep, 0., deep, h), ink);
    }
}

impl Theme {
    /// A small map with a way on it and an arrow as far along as `value` says, from 0 for its start to 1 for its end. The
    /// map moves under the arrow and fades out at its edges into the surface colour, so put it on a card. The app gives the
    /// streets, the parks, the water and the way as a [`RoutePlan`]: it loads nothing, and is no map of the world. Give it
    /// a [`Value`] and set that as the ride goes on. It is as wide as its parent and 180 px high. Give it an
    /// `access_label` with where the user is.
    pub fn route_map(&self, plan: RoutePlan, value: impl Into<Value<f32>>) -> El {
        let gauge = Gauge::new(value.into(), Reach::UNIT, |_, _, _| None);
        let moving = gauge.moving.clone();
        let tint = |color: Color, share: f32| self.surface.lerp(color, share);
        let inks = Inks {
            street: tint(self.muted, 0.22),
            park: tint(self.success, 0.16),
            water: tint(rgb(WATER), 0.26),
            way: self.accent,
            past: tint(self.accent, 0.35),
            behind: self.surface,
        };
        let face = canvas(move |c: &mut Canvas| paint(c, &plan, moving.get().first(), &inks));
        gauge.el(Role::Progress, face).w_full().min_w_0().h(HEIGHT).overflow_hidden()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_of_the_way_is_a_place_on_it() {
        let route = [point(0., 0.), point(0., 0.), point(0., -30.), point(10., -30.)];
        let at = |share| along(&route, share).map(|(part, p, _)| (part, p.x, p.y));
        assert_eq!(at(0.), Some((1, 0., 0.)));
        assert_eq!(at(0.5), Some((1, 0., -20.)));
        assert_eq!(at(1.), Some((2, 10., -30.)));
        assert!(along(&route[..1], 0.5).is_none() && along(&route[..2], 0.5).is_none() && along(&[], 0.).is_none());
        let corner = heading(&route, 0.75);
        assert!(corner.x > 0. && corner.y < 0., "it turns before the corner: {corner:?}");
    }
}
