//! What the system says to the page of a window about its display.

use super::*;
use crate::display;

#[test]
fn a_page_that_asks_for_ticks_gets_them_as_often_as_the_display_shows_a_frame() {
    on_hidden_desktop(|| {
        let stage = Stage::new(options());
        let frame = |rate: Option<f32>| Duration::from_secs_f32(1. / rate.unwrap_or(60.));
        let rate = display::refresh_rate(display::of(stage.handle()));
        stage.on_frame.replace(Some(Box::new(Ui::request_tick)));
        let next = |stage: &Stage| {
            stage.ask(Ui::request_frame);
            let start = Instant::now();
            match stage.settle() {
                Rest::Until(at) => at - start,
                rest => panic!("{rest:?}"),
            }
        };
        let near = |time: Duration, rate| time.abs_diff(frame(rate)) < Duration::from_millis(2);
        assert!(near(next(&stage), rate), "{:?} for {rate:?}", next(&stage));

        // Another program set the display, or the window went to another one.
        stage.window().live.borrow_mut().as_mut().expect("a page").shell.set_refresh_rate(Some(10.));
        assert!(near(next(&stage), Some(10.)));
        stage.send(WM_SIZE, 0, 0);
        assert!(near(next(&stage), Some(10.)), "it is on the same display");
        stage.send(WM_DISPLAYCHANGE, 0, 0);
        assert!(near(next(&stage), rate));
    });
}
