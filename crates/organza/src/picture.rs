//! A picture of the page as its window draws it. A handler asks with [`Ui::take_picture`], and the platform gives the
//! pixels back with [`Ui::answer_pictures`].

use std::fmt::Display;

use crate::image::Image;
use crate::tree::Ui;

/// What is done with a picture, or with the reason why there is none.
pub(crate) type Taken = Box<dyn FnOnce(&mut Ui, Result<Image, String>)>;

impl Ui {
    /// Draws the page into a picture, with the pixels that its window shows, and runs `taken` with it once this event or
    /// frame is over. It gets the reason in words when the page has no pixels or the GPU does not draw it.
    ///
    /// Windows on macOS, Windows and Linux take pictures, and so does a headless app in its next frame. A window that is
    /// hidden may take it only when it is shown again. A page in a browser, on iOS and on Android takes none, and never
    /// runs `taken`.
    pub fn take_picture(&mut self, taken: impl FnOnce(&mut Ui, Result<Image, String>) + 'static) {
        self.window.pictures.push(Box::new(taken));
        self.request_frame();
    }

    /// For a platform crate: whether the page waits for a picture. Draw it then, after [`Ui::prepare`], and give it to
    /// [`Ui::answer_pictures`].
    pub fn wants_picture(&self) -> bool {
        !self.window.pictures.is_empty()
    }

    /// For a platform crate: the page has these pixels. They are BGRA and premultiplied, rows packed and the top one
    /// first, as the renderers give them.
    pub fn answer_pictures<E: Display>(&mut self, (width, height): (usize, usize), bgra: Result<Vec<u8>, E>) {
        let answer = bgra.map_err(|err| err.to_string()).and_then(|mut pixels| {
            pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
            let size = u32::try_from(width).ok().zip(u32::try_from(height).ok()).filter(|&(w, h)| w > 0 && h > 0);
            size.and_then(|(w, h)| Image::new(w, h, pixels)).ok_or_else(|| "the page has no pixels".to_string())
        });
        for taken in std::mem::take(&mut self.window.pictures) {
            taken(self, answer.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::text::FakeText;
    use crate::{div, size};

    #[test]
    fn everyone_who_asked_gets_the_picture_once_or_the_reason_why_there_is_none() {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div());
        ui.prepare();
        assert!(!ui.wants_picture() && !ui.wants_frame());
        let seen = Rc::new(RefCell::new(Vec::new()));
        let ask = |ui: &mut Ui| {
            let seen = seen.clone();
            ui.take_picture(move |_, picture| {
                let picture = picture.map(|image| (image.width, image.height, image.pixels.to_vec()));
                seen.borrow_mut().push(picture);
            });
        };
        ask(&mut ui);
        ask(&mut ui);
        assert!(ui.wants_picture() && ui.wants_frame());
        ui.answer_pictures::<String>((2, 1), Ok(vec![1, 2, 3, 255, 4, 5, 6, 255]));
        let picture = Ok((2, 1, vec![3, 2, 1, 255, 6, 5, 4, 255]));
        assert_eq!(seen.take(), [picture.clone(), picture]);
        assert!(!ui.wants_picture());

        for (size, pixels, reason) in
            [((0, 0), Ok(vec![]), "the page has no pixels"), ((1, 1), Err("no GPU"), "no GPU")]
        {
            ask(&mut ui);
            ui.answer_pictures(size, pixels);
            assert_eq!(seen.take(), [Err(reason.to_string())]);
        }
    }
}
