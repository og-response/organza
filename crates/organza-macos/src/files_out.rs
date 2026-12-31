//! Files of the page that the user drags out of the window to another application.
//!
//! The system drags them for as long as the button is down, and answers at once: the view is the source, and hears
//! when the drag is over. Over this window they come back through the view as every other drag does.
//!
//! Another application may copy the files. It is never offered to move them, and nothing is done to them here,
//! whatever it says that it did. It is not offered to link to them either: on the disk that they are on, the Finder
//! would make aliases rather than copies.

use std::path::PathBuf;

use crate::clipboard::file_url;
use crate::sys::appkit::{NSApplication, NSDragOperation, NSDraggingItem, NSEvent, NSView, NSWorkspace};
use crate::sys::foundation::{NSArray, NSString};
use crate::sys::geometry::{CGPoint, CGRect};
use crate::sys::runtime::ObjectType;
use crate::sys::{MainThreadMarker, Retained};

/// How many files show their icon at the pointer. The system draws them on each other, with their number beside.
const ICONS: usize = 10;

/// The width and the height of such an icon.
const ICON: f64 = 32.;

/// Has the system drag `files` out of `view`, which is a source of drags, from the press that is down. Those that are
/// gone are left out. Answers whether the drag runs: not when all of them are.
pub(crate) fn drag(view: &NSView, press: &NSEvent, files: &[PathBuf]) -> bool {
    let items = items(files, view.point_from(press.location(), None));
    if items.is_empty() {
        return false;
    }
    if let Some(mtm) = MainThreadMarker::new() {
        // The window would come to the front as the files are let go, and get them in the place of one that covered it.
        NSApplication::shared(mtm).leave_windows_in_order();
    }
    let items: Vec<_> = items.iter().map(|item| &**item).collect();
    // SAFETY: the array holds only items, and the caller vouches that the view is a source.
    let session = unsafe { view.begin_drag(&NSArray::from_slice(&items), press, view.as_object()) };
    // They would fly back over the page, and the page would wait for that.
    session.set_flies_back(false);
    true
}

/// What the drag takes along: the address of each file that is there, and its icon at `at`.
fn items(files: &[PathBuf], at: CGPoint) -> Vec<Retained<NSDraggingItem>> {
    let place = CGRect::new(at.x - ICON / 2., at.y - ICON / 2., ICON, ICON);
    let there = files.iter().filter(|file| file.symlink_metadata().is_ok());
    let urls = there.filter_map(|file| Some((file, file_url(file)?)));
    let items = urls.enumerate().map(|(number, (file, url))| {
        // SAFETY: the address of a file can be written to a pasteboard.
        let item = unsafe { NSDraggingItem::new(url.as_object()) };
        let icon = file.to_str().filter(|_| number < ICONS);
        let icon = icon.map(|path| NSWorkspace::shared().icon_of(&NSString::from_text(path)));
        // SAFETY: an image can be drawn there.
        unsafe { item.set_place(place, icon.as_ref().map(|icon| icon.as_object())) };
        item
    });
    items.collect()
}

/// What an application may do with the files. Within this one the keys ask for `Link` and `Generic` too, and say to the
/// page what they say there.
pub(crate) fn offered(is_within: bool) -> NSDragOperation {
    if is_within {
        NSDragOperation::Copy | NSDragOperation::Link | NSDragOperation::Generic
    } else {
        NSDragOperation::Copy
    }
}

/// What a drop of the page's own files is called, of what the keys leave of [`offered`]. `Generic` shows no badge at
/// the pointer: the page knows what it does with them, and the system does not.
pub(crate) fn own_drop(left: NSDragOperation) -> NSDragOperation {
    let all = [NSDragOperation::Generic, NSDragOperation::Copy, NSDragOperation::Link];
    all.into_iter().find(|&one| left.contains(one)).unwrap_or(NSDragOperation::None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_takes_the_files_that_are_there() {
        let gone = PathBuf::from("/tmp/it is gone");
        let files = |all: &[&str]| all.iter().map(PathBuf::from).chain([gone.clone()]).collect::<Vec<_>>();
        assert_eq!(items(&files(&["/usr/bin", "/etc/hosts"]), CGPoint::default()).len(), 2);
        assert_eq!(items(&files(&["/usr"; 12]), CGPoint::default()).len(), 12);
        assert!(items(&files(&[]), CGPoint::default()).is_empty());
    }

    #[test]
    fn another_application_may_only_copy_files() {
        const MOVE: usize = 16;
        const DELETE: usize = 32;
        for is_within in [false, true] {
            assert_eq!(offered(is_within).0 & (MOVE | DELETE), 0);
        }
        assert_eq!(offered(false), NSDragOperation::Copy, "the Finder prefers an alias to a copy");
        assert_eq!(own_drop(offered(true)), NSDragOperation::Generic);
        assert_eq!(own_drop(NSDragOperation::Copy), NSDragOperation::Copy);
        assert_eq!(own_drop(NSDragOperation::None), NSDragOperation::None);
    }
}
