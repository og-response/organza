//! What is known of shells: how one is told to go to a folder, and what its prompts look like.

use std::path::Path;
use std::process::Command;

/// What ends the marks of the shell that this crate starts on Windows. There the system does not tell whether another
/// program, such as a shell far away, has written a mark.
pub(crate) const OWN_MARK: &[u8] = b";organza";

/// A shell whose words are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shell {
    /// One that knows the words of the Bourne shell for this, and so does fish.
    Posix,
    PowerShell,
}

impl Shell {
    /// The shell that `command` starts.
    pub fn of(command: &Command) -> Option<Shell> {
        let name = Path::new(command.get_program()).file_stem()?.to_str()?.to_lowercase();
        match name.as_str() {
            "sh" | "ash" | "bash" | "dash" | "fish" | "ksh" | "mksh" | "zsh" => Some(Shell::Posix),
            "powershell" | "pwsh" => Some(Shell::PowerShell),
            _ => None,
        }
    }

    /// What is typed to go to `folder`. None for a path that is no text, or that has a control character: a shell
    /// would take it for a key, and the name of a folder could then run a command.
    pub fn go_to(self, folder: &Path) -> Option<String> {
        let folder = folder.to_str().filter(|folder| !folder.chars().any(char::is_control))?;
        // What stands in the line although nobody has typed since the prompt came is deleted first: it was typed while a
        // program ran. After a space, many shells keep the line out of their history.
        Some(match self {
            Shell::Posix => {
                let mut quoted = String::with_capacity(folder.len());
                for c in folder.chars() {
                    match c {
                        '\'' => quoted.push_str(r"'\''"),
                        // Between quotes fish takes it for a sign, and the others do not.
                        '\\' => quoted.push_str(r"'\\'"),
                        c => quoted.push(c),
                    }
                }
                format!("\x15 cd -- '{quoted}'\r")
            }
            Shell::PowerShell => {
                let mut quoted = String::with_capacity(folder.len());
                for c in folder.chars() {
                    quoted.push(c);
                    // It takes the quotes of printers for its own too. Two of them stand for one.
                    if matches!(c, '\'' | '\u{2018}'..='\u{201b}') {
                        quoted.push(c);
                    }
                }
                format!("\x1b[1;5H Set-Location -LiteralPath '{quoted}'\r")
            }
        })
    }
}

/// Whether `shown`, what stands before the caret, is a prompt for a new command. In the middle of one shells show `>`,
/// or a name for what is not finished yet, such as `quote>` or `for if>`.
pub(crate) fn is_first_prompt(shown: &str) -> bool {
    let shown = shown.trim();
    let goes_on = shown.ends_with('>') && shown.chars().all(|c| matches!(c, 'a'..='z' | ' ' | '>'));
    !shown.is_empty() && !goes_on
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shells_are_known_by_their_programs() {
        for (program, shell) in [
            ("/bin/bash", Some(Shell::Posix)),
            ("/opt/homebrew/bin/fish", Some(Shell::Posix)),
            ("zsh", Some(Shell::Posix)),
            ("powershell.exe", Some(Shell::PowerShell)),
            ("/usr/bin/nu", None),
            ("vim", None),
        ] {
            assert_eq!(Shell::of(&Command::new(program)), shell, "{program}");
        }
    }

    #[test]
    fn the_name_of_a_folder_runs_nothing() {
        for (folder, posix, power) in [
            ("/tmp/a b", "'/tmp/a b'", "'/tmp/a b'"),
            ("/it's", r"'/it'\''s'", "'/it''s'"),
            (r"/a\", r"'/a'\\''", r"'/a\'"),
            ("/a\u{2019};ls", "'/a\u{2019};ls'", "'/a\u{2019}\u{2019};ls'"),
            ("/$(ls)`ls`", "'/$(ls)`ls`'", "'/$(ls)`ls`'"),
        ] {
            let folder = Path::new(folder);
            assert_eq!(Shell::Posix.go_to(folder), Some(format!("\x15 cd -- {posix}\r")));
            let typed = format!("\x1b[1;5H Set-Location -LiteralPath {power}\r");
            assert_eq!(Shell::PowerShell.go_to(folder), Some(typed));
        }
        for folder in ["/a\rls\r", "/a\nls", "/\x03", "/\x1b[A", "/\u{9b}A"] {
            assert_eq!(Shell::Posix.go_to(Path::new(folder)), None);
            assert_eq!(Shell::PowerShell.go_to(Path::new(folder)), None);
        }
    }

    #[test]
    fn a_prompt_in_the_middle_of_a_command_is_no_first_one() {
        for shown in ["$ ", "~ % ", "PS C:\\> ", "user@host ~> ", "\u{276f} "] {
            assert!(is_first_prompt(shown), "{shown:?}");
        }
        for shown in ["", "   ", "> ", ">> ", "quote> ", "cmdand heredoc> "] {
            assert!(!is_first_prompt(shown), "{shown:?}");
        }
    }
}
