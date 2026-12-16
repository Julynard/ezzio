//! Claude Code's "Do you trust this folder?" question, answered once.
//!
//! Claude Code asks before it works in a folder it hasn't been told to trust,
//! and in the home folder it asks every time ("Yes lasts for this session
//! only"). Ezzio watches the start of a tab's output for the question. When
//! the person answers Yes themselves, Ezzio remembers the folder for that
//! Claude config folder; the next time the question comes up there, Ezzio
//! answers Yes for them.
//!
//! Only this exact question is matched. Any other question, such as the
//! Bypass Permissions warning, is never answered.

use rusqlite::params;

use crate::error::CoreError;
use crate::index::Index;

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS trusted_folders (
    config_dir TEXT NOT NULL,
    folder TEXT NOT NULL,
    PRIMARY KEY (config_dir, folder)
);
";

impl Index {
    pub fn is_trusted(&self, config_dir: &str, folder: &str) -> Result<bool, CoreError> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM trusted_folders WHERE config_dir = ?1 AND folder = ?2",
            params![config_dir, folder],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    pub fn trust_folder(&self, config_dir: &str, folder: &str) -> Result<(), CoreError> {
        self.conn
            .execute("INSERT OR IGNORE INTO trusted_folders (config_dir, folder) VALUES (?1, ?2)", params![config_dir, folder])?;
        Ok(())
    }

    pub fn forget_trusted(&self, config_dir: &str, folder: &str) -> Result<(), CoreError> {
        self.conn.execute("DELETE FROM trusted_folders WHERE config_dir = ?1 AND folder = ?2", params![config_dir, folder])?;
        Ok(())
    }
}

/// What Claude Code sends to pick "Yes, I trust this folder": the second
/// option, so Down then Enter.
pub const ANSWER_YES: [&str; 2] = ["\x1b[B", "\r"];

const HEADING: &str = "Accessing workspace:";
const AFTER_FOLDER: &str = "Quick safety check";
const NO: &str = "No, exit";
const YES: &str = "Yes, I trust this folder";
/// The question comes first; after this much output it can't come any more.
const LOOK_FOR: usize = 256 * 1024;
const KEEP: usize = 32 * 1024;

/// Terminal output as plain text: cursor moves right become spaces (ConPTY
/// draws spaces that way), cursor jumps become line breaks, colours, links
/// and other escape sequences go.
pub fn plain(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut it = raw.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\x1b' => match it.next() {
                Some('[') => {
                    let mut arg = String::new();
                    let mut end = None;
                    for d in it.by_ref() {
                        if ('@'..='~').contains(&d) {
                            end = Some(d);
                            break;
                        }
                        arg.push(d);
                    }
                    match end {
                        Some('C') => {
                            let n = arg.parse::<usize>().unwrap_or(1).clamp(1, 400);
                            out.extend(std::iter::repeat(' ').take(n));
                        }
                        Some('H') | Some('f') | Some('E') => out.push('\n'),
                        _ => {}
                    }
                }
                // OSC (titles, links): up to BEL or ESC \.
                Some(']') => {
                    while let Some(d) = it.next() {
                        if d == '\x07' {
                            break;
                        }
                        if d == '\x1b' {
                            it.next();
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' => {}
            c if c == '\n' || c == '\t' || !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    No,
    Yes,
}

#[derive(Debug, Default)]
enum State {
    #[default]
    Looking,
    /// The question is on screen for this folder.
    Asked(String),
    Done,
}

/// Follows one tab's output for the trust question.
#[derive(Debug, Default)]
pub struct Watch {
    raw: String,
    seen: usize,
    state: State,
}

impl Watch {
    /// Adds output. Returns the folder once, when the whole question
    /// (heading, folder and both answers) has been drawn.
    pub fn feed(&mut self, raw: &str) -> Option<String> {
        if matches!(self.state, State::Done) {
            return None;
        }
        self.seen += raw.len();
        self.raw.push_str(raw);
        if self.raw.len() > KEEP {
            let mut at = self.raw.len() - KEEP;
            while !self.raw.is_char_boundary(at) {
                at += 1;
            }
            self.raw.drain(..at);
        }
        if matches!(self.state, State::Looking) {
            if let Some(folder) = question(&plain(&self.raw)) {
                self.state = State::Asked(folder.clone());
                return Some(folder);
            }
            if self.seen > LOOK_FOR {
                self.done();
            }
        }
        None
    }

    /// The folder of the question on screen, until it is answered.
    pub fn asked(&self) -> Option<&str> {
        match &self.state {
            State::Asked(f) => Some(f),
            _ => None,
        }
    }

    /// The answer the selection marker is on now.
    pub fn selected(&self) -> Option<Choice> {
        self.asked()?;
        let text = plain(&self.raw);
        let at = text.rfind('❯')?;
        let rest = text[at + '❯'.len_utf8()..].trim_start();
        if rest.starts_with(YES) {
            Some(Choice::Yes)
        } else if rest.starts_with(NO) {
            Some(Choice::No)
        } else {
            None
        }
    }

    /// Stops watching: answered, or the session got past the start.
    pub fn done(&mut self) {
        self.state = State::Done;
        self.raw = String::new();
    }
}

/// The folder, when `text` holds the whole trust question.
fn question(text: &str) -> Option<String> {
    let start = text.rfind(HEADING)? + HEADING.len();
    let rest = &text[start..];
    let end = rest.find(AFTER_FOLDER)?;
    let no = rest.find(NO)?;
    let yes = rest.find(YES)?;
    if !(end < no && no < yes) {
        return None;
    }
    // A long folder wraps onto the next row; the row break isn't part of it.
    let folder: String = rest[..end].chars().filter(|&c| c != '\n').collect();
    let folder = folder.trim();
    (!folder.is_empty()).then(|| folder.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_from_conpty_moves() {
        assert_eq!(plain("\x1b[3;2HAccessing\x1b[1Cworkspace:\x1b[m"), "\nAccessing workspace:");
        assert_eq!(plain("a\x1b]8;id=1;https://x\x1b\\b\x07c"), "abc");
        assert_eq!(plain("x\x1b[3Cy\r\n"), "x   y\n");
    }

    #[test]
    fn wrapped_folder_is_joined() {
        let t = "Accessing workspace:\n\n/home/me/a-very-long-fol\nder/x\n\nQuick safety check: ...\n❯ No, exit\n  Yes, I trust this folder";
        assert_eq!(question(t).as_deref(), Some("/home/me/a-very-long-folder/x"));
    }

    #[test]
    fn half_drawn_question_is_not_matched() {
        assert_eq!(question("Accessing workspace:\n/home/me\nQuick safety check\n❯ No, exit"), None);
    }
}
