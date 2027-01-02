//! The window with what draws it in an app: the [`Renderer`] and the letters of the system.

use organza::text;

use super::*;
use crate::renderer::tests::lost;
use crate::renderer::tests::window::read_last;
use crate::testing::on_the_users_desktop;
use crate::text::Text;

/// What the window was asked to draw.
#[derive(Default)]
struct Shown {
    /// The size of every frame that the window took, in device pixels.
    taken: Vec<(u32, u32)>,
    refused: u32,
    /// How many of them it took before it was shown.
    before_it_is_seen: usize,
    /// The pixels of the last frame.
    picture: Vec<u8>,
}

/// The renderer, and what became of its frames.
struct Watched {
    window: Hwnd,
    renderer: Renderer,
    size: (u32, u32),
    log: SharedLog,
    shown: Rc<RefCell<Shown>>,
}

impl Canvas for Watched {
    fn set_clear(&mut self, colour: organza::Color) {
        self.renderer.set_clear(colour);
    }

    fn resize(&mut self, width: u32, height: u32) -> io::Result<()> {
        self.size = (width, height);
        self.renderer.resize(width, height)
    }

    fn frame_ready(&self) -> Option<Handle> {
        self.renderer.frame_ready()
    }

    fn lost(&self) -> Option<Handle> {
        self.renderer.lost()
    }

    fn replace_lost(&mut self) -> io::Result<()> {
        self.renderer.replace_lost()
    }

    fn present(&mut self, ui: &Ui) -> io::Result<bool> {
        let taken = self.renderer.present(ui)?;
        let mut shown = self.shown.borrow_mut();
        if taken {
            shown.taken.push(self.size);
            shown.before_it_is_seen += usize::from(IsWindowVisible(self.window) == 0);
            // The window can take the frame of a device that is gone, which has no pixels.
            shown.picture = read_last(&self.renderer).cloned().unwrap_or_default();
        } else {
            shown.refused += 1;
        }
        Ok(taken)
    }

    fn is_software(&mut self) -> bool {
        self.renderer.is_software()
    }

    fn capture(&mut self, ui: &Ui, (width, height): (usize, usize)) -> io::Result<Vec<u8>> {
        self.renderer.capture(ui, width, height)
    }

    fn trim(&mut self, how: Trim) {
        self.log.borrow_mut().trims.push(how);
        self.renderer.trim(how);
    }
}

fn renderer_of(window: Hwnd) -> Renderer {
    Renderer::for_window(window).expect("a renderer")
}

/// A window with letters on its page.
fn stage(options: WindowOptions) -> (Stage, Rc<RefCell<Shown>>) {
    stage_of(options, renderer_of)
}

fn stage_of(options: WindowOptions, renderer: impl FnOnce(Hwnd) -> Renderer) -> (Stage, Rc<RefCell<Shown>>) {
    let (stage, shown) = watched(options, renderer);
    stage.ask(|ui| ui.append(ui.root(), text("Letters").absolute().left(20.).top(200.).text_size(40.)));
    let before = shown.borrow().taken.len();
    stage.run_until(|| shown.borrow().taken.len() > before);
    assert!(has_letters(&shown.borrow().picture));
    (stage, shown)
}

/// A window whose frames are written down.
fn watched(options: WindowOptions, renderer: impl FnOnce(Hwnd) -> Renderer) -> (Stage, Rc<RefCell<Shown>>) {
    let shown = Rc::<RefCell<Shown>>::default();
    let watched = shown.clone();
    let stage = Stage::drawn_by(options, |window, log| {
        let renderer = renderer(window);
        let letters = Text::new(&renderer);
        (Box::new(Watched { window, renderer, size: (0, 0), log, shown: watched }), Box::new(letters))
    });
    (stage, shown)
}

/// Whether the letters are there: they are the only thing with this much black.
fn has_letters(picture: &[u8]) -> bool {
    picture.chunks(4).filter(|pixel| pixel[..3].iter().all(|part| *part < 40)).count() > 200
}

fn size_of_page(stage: &Stage) -> (u32, u32) {
    let page = stage.page();
    (page.width() as u32, page.height() as u32)
}

#[test]
#[ignore = "shows a window on the user's desktop"]
fn the_first_frame_is_there_before_the_window_is_seen() {
    on_the_users_desktop(|| {
        for decorations in [true, false] {
            let (stage, shown) = watched(WindowOptions { decorations, ..options() }, renderer_of);
            assert_ne!(IsWindowVisible(stage.handle()), 0);
            let shown = shown.borrow();
            assert_eq!((shown.before_it_is_seen, shown.refused), (1, 0));
            assert_eq!(shown.taken[0], size_of_page(&stage));
        }
    });
}

#[test]
fn a_window_that_is_closed_while_it_moves_lets_its_renderer_go() {
    // The system refuses every frame here, so the page asks again and again for the same one.
    on_hidden_desktop(|| close_while_it_moves(&watched(bare(), renderer_of).0));
}

#[test]
#[ignore = "shows a window on the user's desktop"]
fn every_new_size_is_shown_whole_before_the_system_goes_on() {
    on_the_users_desktop(|| {
        let (stage, shown) = stage(bare());
        for n in 0..60 {
            let (width, height) = (300 + n * 7 % 90 * 5, 320 + n * 5 % 60 * 5);
            let before = shown.borrow().taken.len();
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            assert_ne!(SetWindowPos(stage.handle(), ptr::null_mut(), 0, 0, width, height, flags), 0);
            let shown = shown.borrow();
            assert_eq!(shown.taken.len(), before + 1, "one frame for {width} by {height}");
            assert_eq!(shown.taken.last(), Some(&size_of_page(&stage)));
            assert!(has_letters(&shown.picture));
        }
        assert_eq!(shown.borrow().refused, 0);
    });
}

#[test]
#[ignore = "shows a window on the user's desktop"]
fn a_window_that_was_covered_or_minimized_shows_all_of_its_page_again() {
    on_the_users_desktop(|| {
        let (stage, shown) = stage(bare());
        let whole = shown.borrow().picture.clone();
        let RECT { left, top, right, bottom } = stage.place();
        let hidden_and_back = |hide: &dyn Fn(), show: &dyn Fn()| {
            stage.log.borrow_mut().trims.clear();
            hide();
            stage.run_until(|| stage.log.borrow().trims.contains(&Trim::Hidden));
            let before = shown.borrow().taken.len();
            show();
            stage.ask(Ui::request_frame);
            stage.run_until(|| shown.borrow().taken.len() > before);
            stage.settle();
            assert!(shown.borrow().picture == whole, "the page has the pixels that it had");
        };
        let above = Cell::new(ptr::null_mut());
        hidden_and_back(
            &|| {
                above.set(plain_window(RECT { left: left - 9, top: top - 9, right: right + 9, bottom: bottom + 9 }));
                stage.send(messages::WM_LOOK, 0, 0);
            },
            &|| {
                DestroyWindow(above.get());
                stage.send(messages::WM_LOOK, 0, 0);
            },
        );
        hidden_and_back(&|| _ = ShowWindow(stage.handle(), SW_MINIMIZE), &|| {
            _ = ShowWindow(stage.handle(), SW_RESTORE)
        });
    });
}

/// When the device of a window is removed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Removed {
    /// While the page stands still, and nobody asks for a frame.
    AtRest,
    BeforeAFrame,
    BeforeANewSize,
}

#[test]
#[ignore = "shows a window on the user's desktop"]
fn a_window_whose_device_is_removed_shows_all_of_its_page_again() {
    for removed in [Removed::AtRest, Removed::BeforeAFrame, Removed::BeforeANewSize] {
        on_the_users_desktop(move || {
            let turn = lost::turn();
            let mut doomed = None;
            let (stage, shown) = stage_of(bare(), |window| {
                let (renderer, below) = lost::doomed_renderer_of(window, &turn);
                doomed = Some(below);
                renderer
            });
            let whole = shown.borrow().picture.clone();
            let before = shown.borrow().taken.len();
            doomed.expect("the renderer was made").take_away();
            if removed == Removed::BeforeANewSize {
                let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
                assert_ne!(SetWindowPos(stage.handle(), ptr::null_mut(), 0, 0, 500, 400, flags), 0);
                assert_eq!(shown.borrow().taken.last(), Some(&size_of_page(&stage)), "before the system goes on");
                assert!(has_letters(&shown.borrow().picture));
            } else {
                if removed == Removed::BeforeAFrame {
                    stage.ask(Ui::request_frame);
                }
                stage.run_until(|| shown.borrow().taken.len() > before && shown.borrow().picture == whole);
            }
            let before = shown.borrow().taken.len();
            stage.animate();
            stage.run_until(|| shown.borrow().taken.len() > before + 20);
            stage.on_frame.take();
        });
    }
}
