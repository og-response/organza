//! What a page asks of its system, on one that has a single window and gives no files: a browser, a phone.

use organza::{Notification, NotificationId, WindowCommand};

use crate::queue;
use crate::shell::Shell;

impl Shell {
    /// Runs the closures that wait for this window, and answers what the page asked for. A file dialog ends as if the
    /// user had closed it, another window does not open, and the page may close but its place stays. Returns the
    /// notifications to show.
    pub fn serve_alone(&mut self) -> Vec<(NotificationId, Notification)> {
        let window = self.page().window_id();
        for job in queue::take(window) {
            self.run_job(job);
        }
        if self.take_commands().contains(&WindowCommand::Close) && self.may_close() {
            self.close();
            queue::close(window);
        }
        if let Some((id, _)) = self.take_file_dialog() {
            self.ui().answer_file_dialog(id, Vec::new());
        }
        for other in self.ui().take_new_windows() {
            eprintln!("organza: {:?} does not open: there is one window here", other.options.title);
            queue::close(other.id);
        }
        for (id, task) in self.ui().take_window_tasks() {
            if id == window {
                self.run_job(task);
            }
        }
        std::iter::from_fn(|| self.ui().take_notification()).collect()
    }
}
