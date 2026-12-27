//! Platform independent composition logic of the text service.
//!
//! A [`Session`] feeds key events to the engine and keeps the text of the word
//! being typed (the TSF *composition*). The engine reasons about characters
//! already on screen ("delete 2, type `ệ`"); the session replays those
//! operations on the composition text and reports the resulting document edit
//! as an [`Update`], so the COM layer only has to mirror it into the document.

use rustkey_engine::keys::{
    KEY_ALT, KEY_CONTROL, KEY_DELETE, KEY_ENTER, KEY_LEFT_ALT, KEY_LEFT_BRACKET, KEY_LEFT_CONTROL,
    KEY_LEFT_META, KEY_LEFT_SHIFT, KEY_RIGHT_ALT, KEY_RIGHT_BRACKET, KEY_RIGHT_CONTROL,
    KEY_RIGHT_META, KEY_RIGHT_SHIFT, KEY_SHIFT, KEY_TAB, KeyCode, is_letter, is_number,
    key_code_to_char,
};
use rustkey_engine::{CAPS_MASK, Config, KeyInput, MacroTable, Modifiers, OutputOp, Processor};

/// Virtual key of Caps Lock, which never ends a word.
const KEY_CAPS_LOCK: KeyCode = 0x14;

/// How the document must change after a key event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    /// Characters to delete in front of the composition (the engine removed
    /// text that is not part of it, e.g. typed before the text service took
    /// over).
    pub delete_before: usize,
    /// New text of the composition.
    pub text: String,
    /// The composition ends after `text` is written (the text is committed).
    pub end: bool,
}

/// Result of one key event.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyResult {
    /// The application must not process the key itself. Always `true` when
    /// there is an `update`, so that the application calls the service back.
    pub eaten: bool,
    /// Document change to perform before the key is processed further.
    pub update: Option<Update>,
    /// The key was swallowed only to update the document first and must be
    /// sent to the application again afterwards.
    pub replay: bool,
    /// `replay` is handed to the keyboard hook rather than protected from it
    /// with the RustKey injection marker.
    pub replay_to_hook: bool,
    /// The language was switched by the hotkey (`true` = Vietnamese).
    pub language_changed: Option<bool>,
    /// The hotkey asks for a beep.
    pub beep: bool,
}

/// Engine plus the text of the current composition.
#[derive(Debug, Clone)]
pub struct Session {
    processor: Processor,
    text: String,
}

fn is_modifier(key: KeyCode) -> bool {
    matches!(
        key,
        KEY_SHIFT
            | KEY_CONTROL
            | KEY_ALT
            | KEY_LEFT_SHIFT
            | KEY_RIGHT_SHIFT
            | KEY_LEFT_CONTROL
            | KEY_RIGHT_CONTROL
            | KEY_LEFT_ALT
            | KEY_RIGHT_ALT
            | KEY_LEFT_META
            | KEY_RIGHT_META
            | KEY_CAPS_LOCK
    )
}

/// Keys that extend a word; every other key ends (commits) it.
fn is_word_key(key: KeyCode, shift: bool) -> bool {
    is_letter(key) || (!shift && (is_number(key) || matches!(key, KEY_LEFT_BRACKET | KEY_RIGHT_BRACKET)))
}

fn typed_char(input: KeyInput, shift: bool) -> Option<char> {
    let upper = if is_letter(input.key) {
        shift != input.caps_lock
    } else {
        shift
    };
    key_code_to_char(u32::from(input.key) | if upper { CAPS_MASK } else { 0 })
}

impl Session {
    /// Creates a session with the given configuration and macros.
    pub fn new(config: Config, macros: MacroTable) -> Self {
        let mut processor = Processor::new(config);
        processor.set_macros(macros);
        Self {
            processor,
            text: String::new(),
        }
    }

    /// Current configuration.
    pub fn config(&self) -> &Config {
        self.processor.config()
    }

    /// Replaces configuration and macros, dropping the current word.
    pub fn reload(&mut self, config: Config, macros: MacroTable) {
        self.processor.set_macros(macros);
        self.processor.set_config(config);
        self.text.clear();
    }

    /// Forgets the current word without touching the document (the
    /// application ended the composition or the focus moved).
    pub fn reset(&mut self) {
        self.processor.reset();
        self.text.clear();
    }

    /// `true` while a word is being composed.
    pub fn is_composing(&self) -> bool {
        !self.text.is_empty()
    }

    /// Commits the current composition and resets the engine for a handoff to
    /// another input path.
    pub fn finish(&mut self) -> Option<Update> {
        let text = std::mem::take(&mut self.text);
        self.processor.reset();
        (!text.is_empty()).then_some(Update {
            delete_before: 0,
            text,
            end: true,
        })
    }

    /// Processes a key event.
    pub fn key(&mut self, input: KeyInput) -> KeyResult {
        let mut result = self.process(input);
        let Some(update) = result.update.as_mut() else {
            return result;
        };
        // The application only calls back for keys that were eaten, so a key
        // that must reach the application after a document update is either
        // completed here (typed characters) or sent again afterwards.
        if !result.eaten {
            let modifiers = self.processor.modifiers();
            let shift = modifiers.contains(Modifiers::SHIFT);
            let shortcut = modifiers.contains(Modifiers::CONTROL)
                || modifiers.contains(Modifiers::ALT)
                || modifiers.contains(Modifiers::META);
            let character = (input.down && !shortcut && input.key != KEY_DELETE)
                .then(|| typed_char(input, shift))
                .flatten();
            if is_modifier(input.key) || !input.down {
                result.eaten = true;
            } else if let Some(c) = character
                && update.end
            {
                update.text.push(c);
                result.eaten = true;
            } else {
                result.replay = true;
                result.eaten = true;
            }
        }
        result
    }

    fn process(&mut self, input: KeyInput) -> KeyResult {
        let key = input.key;
        let output = self.processor.handle_key(input);
        let mut result = KeyResult {
            eaten: output.consumed,
            language_changed: output.language_changed,
            beep: output.beep,
            ..KeyResult::default()
        };
        if output.language_changed.is_some() && !self.text.is_empty() {
            // The word restarts in the other language: commit what is typed.
            result.update = Some(Update {
                delete_before: 0,
                text: std::mem::take(&mut self.text),
                end: true,
            });
        }
        if !input.down || is_modifier(key) {
            return result;
        }

        let modifiers = self.processor.modifiers();
        let shift = modifiers.contains(Modifiers::SHIFT);
        let shortcut = modifiers.contains(Modifiers::CONTROL)
            || modifiers.contains(Modifiers::ALT)
            || modifiers.contains(Modifiers::META);
        let was_composing = !self.text.is_empty();
        if !self.processor.config().vietnamese && output.ops.is_empty() && !was_composing {
            return result;
        }

        let before = self.text.clone();
        let mut delete_before = 0;
        for op in &output.ops {
            match *op {
                OutputOp::Backspace => {
                    if self.text.pop().is_none() {
                        delete_before += 1;
                    }
                }
                OutputOp::Char(c) => self.text.push(c),
                OutputOp::Key(KEY_ENTER | KEY_TAB) => result.replay = true,
                OutputOp::Key(_) => {}
            }
        }

        let word_key = !shortcut && is_word_key(key, shift);
        if !output.consumed && !shortcut {
            if key == KEY_DELETE {
                result.eaten = self.text.pop().is_some();
            } else if word_key && let Some(c) = typed_char(input, shift) {
                self.text.push(c);
                result.eaten = true;
            }
        }

        let ends = (!word_key && key != KEY_DELETE) || self.text.is_empty();
        let changed = delete_before > 0 || self.text != before;
        if changed || (ends && was_composing) {
            let text = if ends {
                std::mem::take(&mut self.text)
            } else {
                self.text.clone()
            };
            result.update = Some(Update {
                delete_before,
                text,
                end: ends,
            });
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustkey_engine::keys::*;

    /// Minimal model of a document with a composition.
    #[derive(Default)]
    struct Document {
        committed: String,
        composition: String,
    }

    impl Document {
        fn text(&self) -> String {
            format!("{}{}", self.committed, self.composition)
        }

        fn apply(&mut self, update: &Update) {
            if update.delete_before > 0 {
                let kept = self.committed.chars().count().saturating_sub(update.delete_before);
                self.committed = self.committed.chars().take(kept).collect();
            }
            self.composition = update.text.clone();
            if update.end {
                let text = std::mem::take(&mut self.composition);
                self.committed.push_str(&text);
            }
        }

        fn press(&mut self, session: &mut Session, key: KeyCode) {
            let result = session.key(KeyInput::down(key));
            if let Some(update) = &result.update {
                self.apply(update);
            }
            if !result.eaten {
                match key {
                    KEY_DELETE => {
                        self.committed.pop();
                    }
                    _ => self.committed.extend(key_code_to_char(u32::from(key))),
                }
            }
            session.key(KeyInput::up(key));
        }
    }

    fn type_keys(session: &mut Session, keys: &[KeyCode]) -> Document {
        let mut document = Document::default();
        for &key in keys {
            document.press(session, key);
        }
        document
    }

    fn vietnamese() -> Session {
        Session::new(Config::default(), MacroTable::default())
    }

    #[test]
    fn telex_word_stays_in_the_composition() {
        let mut session = vietnamese();
        let document = type_keys(&mut session, &[KEY_V, KEY_I, KEY_E, KEY_E, KEY_T, KEY_J]);
        assert_eq!(document.composition, "việt");
        assert_eq!(document.committed, "");
    }

    #[test]
    fn space_commits_the_word_and_passes_through() {
        let mut session = vietnamese();
        let document = type_keys(&mut session, &[KEY_V, KEY_I, KEY_E, KEY_E, KEY_T, KEY_J, KEY_SPACE]);
        assert_eq!(document.text(), "việt ");
        assert_eq!(document.composition, "");
    }

    #[test]
    fn backspace_edits_the_composition() {
        let mut session = vietnamese();
        let document = type_keys(&mut session, &[KEY_T, KEY_O, KEY_A, KEY_DELETE]);
        assert_eq!(document.composition, "to");
    }

    #[test]
    fn enter_commits_the_word_and_is_sent_again() {
        let mut session = vietnamese();
        for key in [KEY_T, KEY_O, KEY_A] {
            session.key(KeyInput::down(key));
        }
        let result = session.key(KeyInput::down(KEY_ENTER));
        assert!(result.eaten && result.replay);
        assert_eq!(
            result.update,
            Some(Update {
                delete_before: 0,
                text: "toa".into(),
                end: true
            })
        );
    }

    #[test]
    fn backspace_without_composition_is_left_to_the_application() {
        let mut session = vietnamese();
        let result = session.key(KeyInput::down(KEY_DELETE));
        assert!(!result.eaten);
        assert_eq!(result.update, None);
    }

    #[test]
    fn english_mode_passes_letters_through() {
        let mut session = Session::new(
            Config {
                vietnamese: false,
                ..Config::default()
            },
            MacroTable::default(),
        );
        let result = session.key(KeyInput::down(KEY_A));
        assert!(!result.eaten);
        assert_eq!(result.update, None);
    }

    #[test]
    fn shift_makes_the_first_letter_upper_case() {
        let mut session = vietnamese();
        session.key(KeyInput::down(KEY_LEFT_SHIFT));
        let result = session.key(KeyInput::down(KEY_V));
        assert_eq!(result.update.map(|update| update.text), Some("V".to_string()));
    }

    #[test]
    fn macro_in_english_mode_deletes_text_outside_the_composition() {
        let mut macros = MacroTable::default();
        assert!(macros.add("vn", "Việt Nam").is_ok());
        let mut session = Session::new(
            Config {
                vietnamese: false,
                ..Config::default()
            },
            macros,
        );
        let mut document = Document::default();
        for key in [KEY_V, KEY_N] {
            document.press(&mut session, key);
        }
        document.press(&mut session, KEY_SPACE);
        assert_eq!(document.text(), "Việt Nam ");
    }

    #[test]
    fn enter_that_expands_a_macro_is_replayed_without_a_newline() {
        let mut macros = MacroTable::default();
        assert!(macros.add("vn", "Việt Nam").is_ok());
        let mut session = Session::new(Config::default(), macros);
        for key in [KEY_V, KEY_N] {
            session.key(KeyInput::down(key));
        }

        let result = session.key(KeyInput::down(KEY_ENTER));

        assert_eq!(
            result,
            KeyResult {
                eaten: true,
                update: Some(Update {
                    delete_before: 0,
                    text: "Việt Nam".into(),
                    end: true,
                }),
                replay: true,
                replay_to_hook: false,
                language_changed: None,

                beep: false,
            }
        );
    }

    #[test]
    fn finish_commits_text_and_clears_the_composition() {
        let mut session = vietnamese();
        session.key(KeyInput::down(KEY_V));

        assert_eq!(
            session.finish(),
            Some(Update {
                delete_before: 0,
                text: "v".into(),
                end: true,
            })
        );
        assert!(!session.is_composing());
    }
}