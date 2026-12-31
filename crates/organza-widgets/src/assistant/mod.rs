//! Widgets for an app with an assistant in it: a ball that listens and speaks, the box to write in, and the steps that it
//! thinks in.

mod bead;
mod prompt;
#[cfg(test)]
mod tests;
mod thinking;

pub use bead::Voice;
pub use prompt::{Attachment, Prompt, PromptBox, PromptOptions};
pub use thinking::ThinkingSteps;
