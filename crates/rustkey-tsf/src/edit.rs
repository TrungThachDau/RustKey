//! TSF edit sessions. Only cleanup may be deferred; a key edit either runs
//! synchronously in its original context or leaves the key to the application.

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::ptr::null;
use std::rc::Rc;

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfContext, ITfContextComposition, ITfEditSession,
    ITfEditSession_Impl, ITfInsertAtSelection, ITfRange, TF_AE_NONE, TF_ANCHOR_END,
    TF_DEFAULT_SELECTION, TF_ES_ASYNCDONTCARE, TF_ES_READWRITE, TF_ES_SYNC, TF_IAS_QUERYONLY,
    TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::core::{Error, Interface, Result, implement};

use crate::session::Update;

#[derive(Clone)]
pub(crate) struct EditTarget {
    pub client_id: u32,
    pub context: ITfContext,
    pub composition: Option<ITfComposition>,
}

impl EditTarget {
    /// Ends only the original composition; safe to defer when TSF holds a lock.
    pub fn finish(self, sink: ITfCompositionSink) {
        let Some(composition) = self.composition else {
            return;
        };
        let request: ITfEditSession = Finish {
            composition,
            _sink: sink,
        }
        .into();
        // SAFETY: the session owns its COM references, including if queued.
        let _ = unsafe {
            self.context.RequestEditSession(
                self.client_id,
                &request,
                TF_ES_ASYNCDONTCARE | TF_ES_READWRITE,
            )
        };
    }

    pub fn apply(
        &self,
        sink: ITfCompositionSink,
        update: Update,
        expected: Vec<u16>,
        generation: Rc<Cell<u64>>,
    ) -> AppliedEdit {
        let revision = generation.get();
        let state = Rc::new(EditState {
            composition: RefCell::new(self.composition.clone()),
            ..EditState::default()
        });
        let request: ITfEditSession = Write {
            state: Rc::clone(&state),
            generation,
            revision,
            context: self.context.clone(),
            sink,
            update,
            expected,
        }
        .into();
        // SAFETY: the context and edit session are valid COM references.
        let requested = unsafe {
            self.context
                .RequestEditSession(self.client_id, &request, TF_ES_SYNC | TF_ES_READWRITE)
        };
        AppliedEdit {
            complete: state.complete.get() && requested.is_ok_and(|hr| hr.is_ok()),
            wrote_text: state.wrote_text.get(),
            composition: state.composition.take(),
        }
    }
}

pub(crate) struct AppliedEdit {
    pub complete: bool,
    wrote_text: bool,
    pub composition: Option<ITfComposition>,
}

impl AppliedEdit {
    pub fn eats(&self, key_was_handled: bool) -> bool {
        // Starting a composition is not a text change. If only that succeeded,
        // the application must still get the original key.
        key_was_handled && (self.complete || self.wrote_text)
    }
}

fn selection(context: &ITfContext, ec: u32) -> Result<ITfRange> {
    let mut buffer = [TF_SELECTION::default()];
    let mut fetched = 0;
    // SAFETY: the output pointers are valid; the selection range is an owned reference.
    unsafe { context.GetSelection(ec, TF_DEFAULT_SELECTION, &mut buffer, &mut fetched)? };
    let [selection] = buffer;
    let range = ManuallyDrop::into_inner(selection.range);
    range
        .filter(|_| fetched == 1)
        .ok_or_else(|| Error::from(E_FAIL))
}

fn with_preceding_text(
    context: &ITfContext,
    ec: u32,
    range: ITfRange,
    preceding: &str,
    expected: &[u16],
) -> Result<ITfRange> {
    let mut verified: Vec<u16> = preceding.encode_utf16().collect();
    let distance = -i32::try_from(verified.len()).map_err(|_| Error::from(E_FAIL))?;
    verified.extend_from_slice(expected);
    let mut moved = 0;
    // SAFETY: this is an owned range in the edit context; no halt conditions.
    unsafe { range.ShiftStart(ec, distance, &mut moved, null())? };
    if moved != distance || !matches_document(context, ec, &range, &verified)? {
        return Err(E_FAIL.into());
    }
    Ok(range)
}

/// Verify both the caret and the actual text before replacing a live range.
pub(crate) fn matches_document(
    context: &ITfContext,
    ec: u32,
    range: &ITfRange,
    expected: &[u16],
) -> Result<bool> {
    let caret = selection(context, ec)?;
    // SAFETY: the ranges belong to this context and ec grants read access.
    unsafe {
        if !caret.IsEmpty(ec)?.as_bool() || caret.CompareStart(ec, range, TF_ANCHOR_END)? != 0 {
            return Ok(false);
        }
        let mut text = vec![0; expected.len() + 1];
        let mut read = 0;
        range.GetText(ec, 0, &mut text, &mut read)?;
        Ok(read as usize == expected.len() && &text[..expected.len()] == expected)
    }
}

#[derive(Default)]
struct EditState {
    composition: RefCell<Option<ITfComposition>>,
    wrote_text: Cell<bool>,
    complete: Cell<bool>,
}

#[implement(ITfEditSession)]
struct Write {
    state: Rc<EditState>,
    generation: Rc<Cell<u64>>,
    revision: u64,
    context: ITfContext,
    sink: ITfCompositionSink,
    update: Update,
    expected: Vec<u16>,
}

impl Write {
    fn check_context(&self) -> Result<()> {
        if self.generation.get() == self.revision {
            Ok(())
        } else {
            Err(E_FAIL.into())
        }
    }

    fn finish(&self, ec: u32) -> Result<()> {
        let composition = self.state.composition.borrow().clone();
        if let Some(composition) = composition {
            // SAFETY: the edit cookie grants write access to this composition.
            unsafe { composition.EndComposition(ec)? };
            self.state.composition.take();
        }
        Ok(())
    }

    fn write(&self, ec: u32) -> Result<()> {
        self.check_context()?;
        let Update::Replace {
            ref preceding,
            ref text,
            end,
        } = self.update
        else {
            return self.finish(ec);
        };
        let text: Vec<u16> = text.encode_utf16().collect();
        let existing = self.state.composition.borrow().clone();

        // SAFETY: ec grants write access to the context and all ranges below.
        unsafe {
            let range = if let Some(composition) = existing {
                let range = composition.GetRange()?;
                if preceding.is_empty() {
                    if !matches_document(&self.context, ec, &range, &self.expected)? {
                        return Err(E_FAIL.into());
                    }
                    range
                } else {
                    let expanded =
                        with_preceding_text(&self.context, ec, range, preceding, &self.expected)?;
                    self.check_context()?;
                    composition.ShiftStart(ec, &expanded)?;
                    composition.GetRange()?
                }
            } else {
                let insertion = if preceding.is_empty() {
                    // Query first: rejecting the composition cannot erase selected text.
                    self.context
                        .cast::<ITfInsertAtSelection>()?
                        .InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &text)?
                } else {
                    let caret = selection(&self.context, ec)?;
                    if !caret.IsEmpty(ec)?.as_bool() {
                        return Err(E_FAIL.into());
                    }
                    with_preceding_text(&self.context, ec, caret, preceding, &[])?
                };
                self.check_context()?;
                let composition = self
                    .context
                    .cast::<ITfContextComposition>()?
                    .StartComposition(ec, &insertion, &self.sink)?;
                self.state.composition.replace(Some(composition.clone()));
                composition.GetRange()?
            };

            self.check_context()?;
            range.SetText(ec, 0, &text)?;
            self.state.wrote_text.set(true);

            self.check_context()?;
            range.Collapse(ec, TF_ANCHOR_END)?;
            let caret = TF_SELECTION {
                range: ManuallyDrop::new(Some(range)),
                style: TF_SELECTIONSTYLE {
                    ase: TF_AE_NONE,
                    fInterimChar: false.into(),
                },
            };
            let moved = self.context.SetSelection(ec, std::slice::from_ref(&caret));
            drop(ManuallyDrop::into_inner(caret.range));
            moved?;
        }

        if end {
            self.finish(ec)?;
        }
        Ok(())
    }
}

impl ITfEditSession_Impl for Write_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        let result = self.write(ec);
        self.state.complete.set(result.is_ok());
        if result.is_err() {
            let _ = self.finish(ec);
        }
        result
    }
}

#[implement(ITfEditSession)]
struct Finish {
    composition: ITfComposition,
    // Pin the service while TSF holds a queued edit session.
    _sink: ITfCompositionSink,
}

impl ITfEditSession_Impl for Finish_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        // SAFETY: ec grants write access to the original context.
        unsafe { self.composition.EndComposition(ec) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_write_leaves_the_original_key_to_the_app() {
        let result = AppliedEdit {
            complete: false,
            wrote_text: false,
            composition: None,
        };
        assert!(!result.eats(true));
    }

    #[test]
    fn failed_caret_move_does_not_duplicate_a_key_already_written() {
        let result = AppliedEdit {
            complete: false,
            wrote_text: true,
            composition: None,
        };
        assert!(result.eats(true));
    }

    #[test]
    fn commit_never_eats_a_native_action_key() {
        let result = AppliedEdit {
            complete: true,
            wrote_text: false,
            composition: None,
        };
        assert!(!result.eats(false));
    }
}

#[cfg(test)]
#[path = "tsf_smoke.rs"]
mod tsf_smoke;
