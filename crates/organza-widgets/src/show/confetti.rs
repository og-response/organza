//! Confetti over a page.

use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::rc::Rc;

use organza::{Canvas, Color, El, Lasting, Local, Point, Ui, point};

use crate::effects::cursor::{Drawn, Shared, over, play};
use crate::effects::{chance, part};
use crate::value::Show;
use crate::{Theme, Value};

/// How many pieces a burst has, and how long they fall, in seconds.
const PIECES: usize = 150;
const FALL: f32 = 3.4;
/// How fast a piece falls at last, in logical pixels a second, and how soon the air takes its speed.
const LAST: f32 = 230.;
const AIR: f32 = 2.4;
/// Bursts at a time. One more takes the place of the first.
const MOST: usize = 4;

struct Paper {
    /// How long ago each burst was, and its number.
    bursts: RefCell<Vec<(f32, usize)>>,
    thrown: Cell<usize>,
    colors: Cell<[Color; 4]>,
}

/// Where the piece `k` of the burst `seed` is after `age` seconds over a page of this size: its four corners.
fn piece(size: Point, seed: usize, k: usize, age: f32) -> [Point; 4] {
    let dice = |n: usize| chance(seed * 7919 + k * 11 + n);
    // One half comes from each lower corner, up and to the middle.
    let left = k.is_multiple_of(2);
    let (from, side) = if left { (point(0., size.y), 1.) } else { (point(size.x, size.y), -1.) };
    let angle = (38. + 44. * dice(0)).to_radians();
    let far = 0.45 + 0.65 * dice(1);
    let speed = point(angle.cos() * side * size.x * 0.75, -angle.sin() * size.y * 1.05 - LAST / AIR);
    let slow = 1. - (-AIR * age).exp();
    let sway = (age * (2. + 3. * dice(2)) + TAU * dice(3)).sin() * 14. * slow;
    let at =
        point(from.x + speed.x * far * slow + sway, from.y + speed.y * far * slow + LAST * (0.7 + 0.6 * dice(4)) * age);
    let (sin, cos) = (TAU * dice(5) + age * (dice(6) - 0.5) * 9.).sin_cos();
    // It turns over as it falls, so its one side gets shorter and longer.
    let flat = (TAU * dice(7) + age * (5. + 7. * dice(8))).cos();
    let (w, h) = (3.5 + 2.5 * dice(9), (2.2 + 2. * dice(10)) * flat);
    [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| point(at.x + x * cos - y * sin, at.y + x * sin + y * cos))
}

impl Drawn for Paper {
    fn step(&self, secs: Option<f32>) -> bool {
        let mut bursts = self.bursts.borrow_mut();
        let Some(secs) = secs else {
            bursts.clear();
            return false;
        };
        bursts.iter_mut().for_each(|burst| burst.0 += secs);
        bursts.retain(|burst| burst.0 < FALL);
        !bursts.is_empty()
    }

    fn draw(&self, c: &mut Canvas) {
        let (size, colors) = (point(c.size.w, c.size.h), self.colors.get());
        for &(age, seed) in self.bursts.borrow().iter() {
            let left = 1. - part(age, FALL - 0.7, FALL);
            for k in 0..PIECES {
                c.quad(piece(size, seed, k, age), colors[k / 2 % colors.len()].opacity(left));
            }
        }
    }

    fn take(&self, next: &Self) {
        self.colors.set(next.colors.get());
    }
}

/// Throws the confetti when the number of the bursts grows.
struct Thrower {
    bursts: Value<usize>,
    paper: Shared<Paper>,
}

impl Lasting for Thrower {
    fn fits(&self, next: &Self) -> bool {
        self.bursts.fits(&next.bursts)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.bursts.go_on(ui, self, &next.bursts, false);
    }
}

impl Show<usize> for Thrower {
    fn show(&self, ui: &mut Ui, now: usize) {
        let over = self.paper.get();
        let before = over.state.thrown.replace(now);
        if now <= before || ui.reduced_motion() {
            return;
        }
        {
            let mut bursts = over.state.bursts.borrow_mut();
            if bursts.len() == MOST {
                bursts.remove(0);
            }
            bursts.push((0., now));
        }
        play(ui, over);
    }
}

impl Theme {
    /// `page` over which confetti flies each time that the number `bursts` grows: for the end of something long, such as the
    /// last step of a course. It comes from both lower corners, in four colours of the theme, and has fallen after three and
    /// a half seconds. It takes no clicks and asks for frames only while it falls. With reduced motion there is none, so say
    /// in words too what has been done. It fills what it is in, as a page does.
    ///
    /// ```
    /// use organza::El;
    /// use organza_widgets::{Theme, Value};
    ///
    /// fn course(theme: &Theme, content: El, done: &Value<usize>) -> El {
    ///     let count = done.clone();
    ///     let finish = theme.primary_button("Finish").on_click(move |ui, _| count.set(ui, count.get() + 1));
    ///     theme.confetti(content.child(finish), done)
    /// }
    /// ```
    pub fn confetti(&self, page: impl Into<El>, bursts: impl Into<Value<usize>>) -> El {
        let bursts = bursts.into();
        let paper = Paper {
            bursts: RefCell::default(),
            thrown: Cell::new(bursts.get()),
            colors: Cell::new([self.focus, self.success, self.warning, self.danger]),
        };
        let (el, paper) = over(page.into(), paper);
        let thrower = Rc::new(Thrower { bursts: bursts.clone(), paper });
        bursts.shown_by(&thrower);
        let thrower = Local::of(&thrower);
        // A page does not scroll itself, so this is never called. It keeps the thrower as long as the node.
        el.local(&thrower).on_scroll_metrics(move |_, _, _| _ = &thrower)
    }
}
