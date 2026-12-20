//! The page's part of the window around it: what a handler asks the window to
//! do. The platform takes the commands with [`Ui::take_window_commands`].

use crate::tree::Ui;

/// What the page asks its window to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCommand {
    /// Minimize the window.
    Minimize,
    /// Maximize the window, or give it its size back when it is maximized.
    ToggleMaximize,
    /// Close the window, as the system's close button does.
    Close,
}

/// The window as the page knows it.
#[derive(Default)]
pub(crate) struct Window {
    commands: Vec<WindowCommand>,
    maximized: bool,
}

/// What an app asks of its window, from any handler. `organza-desktop` windows
/// do it. `organza-macos` does not yet, and nothing happens there.
impl Ui {
    /// Minimizes the window.
    pub fn minimize_window(&mut self) {
        self.ask_window(WindowCommand::Minimize);
    }

    /// Maximizes the window, or gives it its size back when it is maximized.
    pub fn toggle_maximize_window(&mut self) {
        self.ask_window(WindowCommand::ToggleMaximize);
    }

    /// Closes the window, as the system's close button does: [`crate::App::closing`] runs first.
    pub fn close_window(&mut self) {
        self.ask_window(WindowCommand::Close);
    }

    /// Whether the window is maximized. A frame runs when that changes, so
    /// [`crate::App::frame`] can show it.
    pub fn window_maximized(&self) -> bool {
        self.window.maximized
    }
}

/// For a platform crate: the other side of the window.
impl Ui {
    /// What the page asked of the window since the last call, in order.
    pub fn take_window_commands(&mut self) -> Vec<WindowCommand> {
        std::mem::take(&mut self.window.commands)
    }

    /// Tells the page whether its window is maximized.
    pub fn set_window_maximized(&mut self, maximized: bool) {
        if self.window.maximized != maximized {
            self.window.maximized = maximized;
            self.request_frame();
        }
    }

    /// Keeps `command` for the platform. A command that waits already is not
    /// kept twice, and a second toggle takes the first one back.
    fn ask_window(&mut self, command: WindowCommand) {
        let waits = self.window.commands.iter().position(|c| *c == command);
        match waits {
            Some(i) if command == WindowCommand::ToggleMaximize => {
                self.window.commands.remove(i);
            }
            Some(_) => {}
            None => self.window.commands.push(command),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::FakeText;
    use crate::{El, div, size};

    fn ui(page: El) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page);
        ui.prepare();
        ui
    }

    #[test]
    fn commands_come_in_order_once_and_two_toggles_are_none() {
        let mut ui = ui(div());
        ui.toggle_maximize_window();
        ui.minimize_window();
        ui.minimize_window();
        ui.toggle_maximize_window();
        ui.close_window();
        assert_eq!(ui.take_window_commands(), [WindowCommand::Minimize, WindowCommand::Close]);
        assert!(ui.take_window_commands().is_empty());
    }

    #[test]
    fn a_change_of_the_maximized_state_asks_for_a_frame() {
        let mut ui = ui(div());
        assert!(!ui.window_maximized() && !ui.wants_frame());
        ui.set_window_maximized(true);
        assert!(ui.window_maximized() && ui.wants_frame());
    }
}
