//! Converts the engine's keyboard output into edits of one TSF composition.

use rustkey_engine::keys::{
    KEY_DELETE, KEY_LEFT_BRACKET, KEY_NUM_LOCK, KEY_RIGHT_BRACKET, KEY_SCROLL_LOCK, KEY_SPACE,
    KeyCode, is_letter, is_number, key_code_to_char,
};
use rustkey_engine::{CAPS_MASK, Config, KeyInput, MacroTable, Modifiers, OutputOp, Processor};

const KEY_CAPS_LOCK: KeyCode = 0x14;
/// Bound the history used to verify an engine edit beyond a committed boundary.
const TAIL_BYTES: usize = 512;

/// A document edit, optionally including a verified suffix of the previous word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    /// End the composition without rewriting it.
    Commit,
    /// Replace the composition (or current selection when starting a word).
    Replace {
        preceding: String,
        text: String,
        end: bool,
    },
}

/// The edit to apply before deciding whether the application gets the original key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyResult {
    pub eaten: bool,
    pub update: Option<Update>,
    pub language_changed: Option<bool>,
    pub beep: bool,
}

/// Engine plus the text expected in the current composition.
#[derive(Debug, Clone)]
pub struct Session {
    processor: Processor,
    text: String,
    tail: String,
}

fn is_word_key(key: KeyCode, shift: bool) -> bool {
    is_letter(key)
        || (!shift && (is_number(key) || matches!(key, KEY_LEFT_BRACKET | KEY_RIGHT_BRACKET)))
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
    pub fn new(config: Config, macros: MacroTable) -> Self {
        let mut processor = Processor::new(config);
        processor.set_macros(macros);
        Self {
            processor,
            text: String::new(),
            tail: String::new(),
        }
    }

    pub fn config(&self) -> &Config {
        self.processor.config()
    }

    pub fn reload(&mut self, config: Config, macros: MacroTable) {
        self.processor.set_macros(macros);
        self.processor.set_config(config);
        self.text.clear();
        self.tail.clear();
    }

    /// Discard context and any key state that might have been released elsewhere.
    pub fn reset(&mut self) {
        self.clear_context();
        self.processor.reset_all();
    }

    fn clear_context(&mut self) {
        self.processor.handle_mouse_click();
        self.text.clear();
        self.tail.clear();
    }

    pub fn is_composing(&self) -> bool {
        !self.text.is_empty()
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    pub(crate) fn sync_modifiers(&mut self, modifiers: Modifiers) {
        self.processor.sync_modifiers(modifiers);
    }

    pub fn finish(&mut self) -> Option<Update> {
        let had_text = self.is_composing();
        self.clear_context();
        self.processor.reset();
        had_text.then_some(Update::Commit)
    }

    fn commit_word(&mut self) -> Option<Update> {
        let had_text = self.is_composing();
        let text = std::mem::take(&mut self.text);
        self.remember(&text);
        had_text.then_some(Update::Commit)
    }

    fn remember(&mut self, text: &str) {
        self.tail.push_str(text);
        let keep = self
            .tail
            .ceil_char_boundary(self.tail.len().saturating_sub(TAIL_BYTES));
        self.tail.drain(..keep);
    }

    pub fn key(&mut self, input: KeyInput) -> KeyResult {
        let key = input.key;
        let output = self.processor.handle_key_without_browser_workaround(input);
        let mut result = KeyResult {
            eaten: output.consumed,
            language_changed: output.language_changed,
            beep: output.beep,
            ..KeyResult::default()
        };
        if output.language_changed.is_some() {
            result.update = self.finish();
            return result;
        }
        if !input.down
            || Modifiers::from_key(key).is_some()
            || matches!(key, KEY_CAPS_LOCK | KEY_NUM_LOCK | KEY_SCROLL_LOCK)
        {
            return result;
        }

        let modifiers = self.processor.modifiers();
        if modifiers.contains(Modifiers::CONTROL)
            || modifiers.contains(Modifiers::ALT)
            || modifiers.contains(Modifiers::META)
        {
            // A shortcut belongs to the application, not to the document edit.
            result.eaten = false;
            result.update = self.finish();
            return result;
        }

        let character = typed_char(input, modifiers.contains(Modifiers::SHIFT));
        let config = self.processor.config();
        let word_key = if config.vietnamese {
            is_word_key(key, modifiers.contains(Modifiers::SHIFT))
        } else {
            config.use_macro
                && config.use_macro_in_english_mode
                && !self.processor.macros().is_empty()
                && key != KEY_SPACE
                && character.is_some()
        };

        let mut text = self.text.clone();
        let mut preceding = Vec::new();
        for op in output.ops {
            match op {
                OutputOp::Backspace => {
                    if text.pop().is_some() {
                        continue;
                    }
                    let Some(c) = self.tail.pop() else {
                        // The engine wants more context than we can verify.
                        result.eaten = false;
                        result.update = self.finish();
                        return result;
                    };
                    preceding.push(c);
                }
                OutputOp::Char(c) => text.push(c),
                // Enter, Tab, and other non-text keys retain their native action.
                OutputOp::Key(_) => result.eaten = false,
            }
        }

        if !output.consumed {
            if key == KEY_DELETE {
                result.eaten = text.pop().is_some();
            } else if word_key && let Some(c) = character {
                text.push(c);
                result.eaten = true;
            }
        }

        let end = (!word_key && key != KEY_DELETE) || text.is_empty();
        if text != self.text || !preceding.is_empty() {
            if end {
                self.text.clear();
                self.remember(&text);
            } else {
                self.text.clone_from(&text);
            }
            result.update = Some(Update::Replace {
                preceding: preceding.into_iter().rev().collect(),
                text,
                end,
            });
        } else if end {
            result.update = self.commit_word();
        }
        if end && !result.eaten {
            // These are predictions, not permission to change the document.
            // The edit session must verify any prefix it plans to replace.
            if key == KEY_DELETE {
                self.tail.pop();
            } else if let Some(c) = character {
                self.remember(c.encode_utf8(&mut [0; 4]));
            } else {
                self.tail.clear();
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustkey_engine::keys::*;

    #[derive(Default)]
    struct Document {
        committed: String,
        composition: String,
    }

    impl Document {
        fn text(&self) -> String {
            format!("{}{}", self.committed, self.composition)
        }

        fn press(&mut self, session: &mut Session, key: KeyCode) -> KeyResult {
            let result = session.key(KeyInput::down(key));
            match &result.update {
                Some(Update::Commit) => self
                    .committed
                    .push_str(&std::mem::take(&mut self.composition)),
                Some(Update::Replace {
                    preceding,
                    text,
                    end,
                }) => {
                    assert!(self.committed.ends_with(preceding));
                    self.committed
                        .truncate(self.committed.len() - preceding.len());
                    self.composition.clone_from(text);
                    if *end {
                        self.committed
                            .push_str(&std::mem::take(&mut self.composition));
                    }
                }
                None => {}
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
            result
        }
    }

    fn vietnamese() -> Session {
        Session::new(Config::default(), MacroTable::default())
    }

    #[test]
    fn telex_word_stays_in_the_composition_until_space() {
        let mut session = vietnamese();
        let mut document = Document::default();
        for key in [KEY_V, KEY_I, KEY_E, KEY_E, KEY_T, KEY_J] {
            document.press(&mut session, key);
        }
        assert_eq!(document.composition, "việt");

        let space = document.press(&mut session, KEY_SPACE);
        assert_eq!(space.update, Some(Update::Commit));
        assert!(!space.eaten);
        assert_eq!(document.text(), "việt ");
    }

    #[test]
    fn non_text_keys_commit_before_the_original_event_reaches_the_app() {
        for key in [KEY_ENTER, KEY_TAB, KEY_LEFT, KEY_HOME, KEY_FORWARD_DELETE] {
            let mut session = vietnamese();
            session.key(KeyInput::down(KEY_V));

            let result = session.key(KeyInput::down(key));

            assert_eq!(result.update, Some(Update::Commit));
            assert!(!result.eaten);
        }
    }

    #[test]
    fn backspace_clears_the_last_character_without_deleting_committed_text() {
        let mut session = vietnamese();
        let mut document = Document {
            committed: "prefix ".into(),
            ..Document::default()
        };
        document.press(&mut session, KEY_V);
        let backspace = document.press(&mut session, KEY_DELETE);
        assert!(backspace.eaten);
        assert_eq!(document.text(), "prefix ");
        assert!(!session.is_composing());

        assert!(!document.press(&mut session, KEY_DELETE).eaten);
        assert_eq!(document.text(), "prefix");
    }

    #[test]
    fn english_mode_without_macros_leaves_letters_to_the_app() {
        let mut session = Session::new(
            Config {
                vietnamese: false,
                ..Config::default()
            },
            MacroTable::default(),
        );
        assert_eq!(session.key(KeyInput::down(KEY_A)), KeyResult::default());
    }

    #[test]
    fn macro_in_english_mode_replaces_only_the_composition()
    -> Result<(), rustkey_engine::MacroError> {
        let mut macros = MacroTable::default();
        macros.add("vn", "Việt Nam")?;
        let mut session = Session::new(
            Config {
                vietnamese: false,
                ..Config::default()
            },
            macros,
        );
        let mut document = Document {
            committed: "prefix ".into(),
            ..Document::default()
        };
        for key in [KEY_V, KEY_N, KEY_SPACE] {
            document.press(&mut session, key);
        }
        assert_eq!(document.text(), "prefix Việt Nam ");
        Ok(())
    }

    #[test]
    fn enter_expands_a_macro_without_synthesizing_a_newline()
    -> Result<(), rustkey_engine::MacroError> {
        let mut macros = MacroTable::default();
        macros.add("vn", "Việt Nam")?;
        let mut session = Session::new(Config::default(), macros);
        for key in [KEY_V, KEY_N] {
            session.key(KeyInput::down(key));
        }

        let result = session.key(KeyInput::down(KEY_ENTER));

        assert_eq!(
            result.update,
            Some(Update::Replace {
                preceding: String::new(),
                text: "Việt Nam".into(),
                end: true
            })
        );
        assert!(!result.eaten);
        Ok(())
    }

    #[test]
    fn a_missed_modifier_release_does_not_leave_shift_stuck() {
        let mut session = vietnamese();
        session.key(KeyInput::down(KEY_LEFT_SHIFT));
        session.sync_modifiers(Modifiers::NONE);
        session.key(KeyInput::down(KEY_V));
        assert_eq!(session.text(), "v");
    }

    #[test]
    fn a_shortcut_held_across_focus_changes_is_not_typed_as_text() {
        let mut session = vietnamese();
        session.sync_modifiers(Modifiers::CONTROL);
        assert_eq!(session.key(KeyInput::down(KEY_V)), KeyResult::default());
    }

    #[test]
    fn hook_workaround_does_not_insert_invisible_text_in_composition() {
        let mut session = Session::new(
            Config {
                fix_recommend_browser: true,
                ..Config::default()
            },
            MacroTable::default(),
        );
        let mut document = Document::default();
        for key in [KEY_V, KEY_I, KEY_E, KEY_E, KEY_T, KEY_J] {
            document.press(&mut session, key);
        }
        assert_eq!(document.text(), "việt");
    }

    #[test]
    fn accent_after_deleting_a_boundary_reopens_the_previous_word() {
        for boundary in [KEY_SPACE, KEY_COMMA] {
            let mut session = vietnamese();
            let mut document = Document::default();
            for key in [
                KEY_V, KEY_I, KEY_E, KEY_E, KEY_T, boundary, KEY_DELETE, KEY_J,
            ] {
                document.press(&mut session, key);
            }
            assert_eq!(document.text(), "việt");
        }
    }

    #[test]
    fn vietnamese_macro_can_include_preceding_punctuation() -> Result<(), rustkey_engine::MacroError>
    {
        let mut macros = MacroTable::default();
        macros.add(":vn", "Việt Nam")?;
        let mut session = Session::new(Config::default(), macros);
        let mut document = Document::default();
        session.key(KeyInput::down(KEY_LEFT_SHIFT));
        let colon = session.key(KeyInput::down(KEY_SEMICOLON));
        assert!(!colon.eaten);
        document.committed.push(':');
        session.key(KeyInput::up(KEY_LEFT_SHIFT));
        for key in [KEY_V, KEY_N, KEY_SPACE] {
            document.press(&mut session, key);
        }
        assert_eq!(document.text(), "Việt Nam ");
        Ok(())
    }
}
