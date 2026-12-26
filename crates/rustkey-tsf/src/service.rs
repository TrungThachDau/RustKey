//! The COM text service: key handling and composition editing.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::ptr::null;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use rustkey_engine::KeyInput;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    SendInput, VIRTUAL_KEY, VK_CAPITAL,
};
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl, ITfContext, ITfContextComposition,
    ITfDocumentMgr, ITfEditSession, ITfEditSession_Impl, ITfKeyEventSink, ITfKeyEventSink_Impl,
    ITfKeystrokeMgr, ITfRange, ITfSource, ITfTextInputProcessor_Impl, ITfTextInputProcessorEx,
    ITfTextInputProcessorEx_Impl, ITfThreadMgr, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl,
    TF_AE_NONE, TF_ANCHOR_END, TF_ANCHOR_START, TF_DEFAULT_SELECTION, TF_ES_READWRITE, TF_ES_SYNC,
    TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::core::{BOOL, Error, IUnknownImpl, Interface, Ref, Result, implement};

use crate::session::{KeyResult, Session, Update};
use crate::{activity, store, tray};

/// `dwExtraInfo` of keys re-sent by the text service; same value as the tray
/// process uses for the events it injects.
const INJECTED_MARKER: usize = 0x5255_5354;

/// Number of live service objects (see `DllCanUnloadNow`).
pub static LIVE_OBJECTS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone)]
struct Pending {
    key: u16,
    down: bool,
    result: KeyResult,
}

struct State {
    thread_mgr: Option<ITfThreadMgr>,
    client_id: u32,
    thread_sink_cookie: Option<u32>,
    session: Session,
    settings_stamp: Option<SystemTime>,
    executable: Option<String>,
    /// Typing goes through the text service; otherwise keys are left to the
    /// keyboard hook of `rustkey.exe`.
    ime_enabled: bool,
    composition: Option<ITfComposition>,
    /// Result computed by `OnTestKey*`, consumed by the matching `OnKey*`.
    pending: Option<Pending>,
    active: bool,
}

impl State {
    fn new() -> Self {
        let settings_stamp = store::settings_modified();
        let settings = store::load_settings();
        let executable = std::env::current_exe()
            .ok()
            .and_then(|path| path.to_str().map(str::to_lowercase));
        let ime_enabled = settings.ime_enabled_for(executable.as_deref());
        let macros = store::load_macros();
        Self {
            thread_mgr: None,
            client_id: 0,
            thread_sink_cookie: None,
            session: Session::new(settings.config, macros),
            settings_stamp,
            executable,
            ime_enabled,
            composition: None,
            pending: None,
            active: false,
        }
    }

    /// Re-reads the settings if the tray process or the settings window
    /// changed them. Only between words, as it starts a new one.
    fn refresh_settings(&mut self) {
        if self.session.is_composing() {
            return;
        }
        let stamp = store::settings_modified();
        if stamp != self.settings_stamp {
            self.settings_stamp = stamp;
            let settings = store::load_settings();
            self.ime_enabled = settings.ime_enabled_for(self.executable.as_deref());
            let macros = store::load_macros();
            self.session.reload(settings.config, macros);
        }
    }

    fn forget_word(&mut self) {
        self.composition = None;
        self.pending = None;
        self.session.reset();
    }
}

#[implement(ITfTextInputProcessorEx, ITfKeyEventSink, ITfThreadMgrEventSink, ITfCompositionSink)]
pub struct TextService {
    state: RefCell<State>,
}

impl TextService {
    pub fn new() -> Self {
        LIVE_OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self {
            state: RefCell::new(State::new()),
        }
    }

    fn state(&self) -> Result<std::cell::RefMut<'_, State>> {
        self.state.try_borrow_mut().map_err(|_| Error::from(E_FAIL))
    }

    /// Runs the engine for a key, or returns the result cached by the test
    /// call that precedes the real one.
    fn result_for(&self, key: u16, down: bool, test: bool) -> Result<KeyResult> {
        let mut state = self.state()?;
        let cached = match state.pending.take() {
            Some(pending) if pending.key == key && pending.down == down && (!test || pending.result.eaten) => {
                if test {
                    state.pending = Some(pending.clone());
                }
                Some(pending.result)
            }
            _ => None,
        };
        if let Some(result) = cached {
            return Ok(result);
        }

        state.refresh_settings();
        if !state.ime_enabled && !state.session.is_composing() {
            return Ok(KeyResult::default());
        }
        // SAFETY: GetKeyState has no memory safety requirements.
        let caps_lock = unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) } & 1 != 0;
        let result = state.session.key(KeyInput { key, down, caps_lock });
        if let Some(vietnamese) = result.language_changed {
            tray::language_changed(vietnamese);
        }
        if result.beep {
            tray::beep();
        }
        if test {
            state.pending = Some(Pending {
                key,
                down,
                result: result.clone(),
            });
        }
        Ok(result)
    }
}

impl TextService_Impl {
    fn handle_key(
        &self,
        context: Ref<'_, ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
        down: bool,
        test: bool,
    ) -> Result<BOOL> {
        if activity::is_remote_host() {
            return Ok(false.into());
        }
        let key = u16::try_from(wparam.0).map_err(|_| Error::from(E_INVALIDARG))?;
        let result = self.result_for(key, down, test)?;
        if !test {
            if let Some(update) = result.update.clone()
                && let Some(context) = context.as_ref()
            {
                self.apply(context, update);
            }
            if result.replay {
                replay_key(key, lparam);
            }
        }
        Ok(result.eaten.into())
    }

    /// Mirrors `update` into the document with a synchronous edit session.
    fn apply(&self, context: &ITfContext, update: Update) {
        let (client_id, composition) = match self.state() {
            Ok(state) => (state.client_id, state.composition.clone()),
            Err(_) => return,
        };
        let composition = Rc::new(RefCell::new(composition));
        let edit: ITfEditSession = EditSession {
            context: context.clone(),
            sink: self.to_interface(),
            composition: Rc::clone(&composition),
            update,
        }
        .into();
        // SAFETY: `edit` and `context` are valid COM objects.
        let requested = unsafe { context.RequestEditSession(client_id, &edit, TF_ES_SYNC | TF_ES_READWRITE) };
        let Ok(mut state) = self.state() else { return };
        if requested.is_ok_and(|result| result.is_ok()) {
            state.composition = composition.take();
        } else {
            state.forget_word();
        }
    }
}

impl Drop for TextService {
    fn drop(&mut self) {
        LIVE_OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Sends the key again so the application sees it after the document update.
fn replay_key(key: u16, lparam: LPARAM) {
    let bits = lparam.0 as u32;
    let scan = ((bits >> 16) & 0xFF) as u16;
    let extended = bits & (1 << 24) != 0;
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key),
                wScan: scan,
                dwFlags: if extended { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: INJECTED_MARKER,
            },
        },
    };
    // SAFETY: a single, fully initialized INPUT structure.
    unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, thread_mgr: Ref<'_, ITfThreadMgr>, client_id: u32) -> Result<()> {
        self.ActivateEx(thread_mgr, client_id, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        let (thread_mgr, cookie, client_id, was_active) = {
            let mut state = self.state()?;
            state.forget_word();
            let was_active = std::mem::replace(&mut state.active, false);
            (state.thread_mgr.take(), state.thread_sink_cookie.take(), state.client_id, was_active)
        };
        if let Some(thread_mgr) = thread_mgr {
            // SAFETY: the sinks were advised in `ActivateEx` on this manager.
            unsafe {
                if let Ok(keystrokes) = thread_mgr.cast::<ITfKeystrokeMgr>() {
                    let _ = keystrokes.UnadviseKeyEventSink(client_id);
                }
                if let (Some(cookie), Ok(source)) = (cookie, thread_mgr.cast::<ITfSource>()) {
                    let _ = source.UnadviseSink(cookie);
                }
            }
        }
        if was_active {
            activity::leave();
        }
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(&self, thread_mgr: Ref<'_, ITfThreadMgr>, client_id: u32, _flags: u32) -> Result<()> {
        let thread_mgr = thread_mgr.ok()?.clone();
        let key_sink: ITfKeyEventSink = self.to_interface();
        let thread_sink: ITfThreadMgrEventSink = self.to_interface();
        // SAFETY: the sinks are valid COM objects that stay alive until `Deactivate`.
        let cookie = unsafe {
            thread_mgr
                .cast::<ITfKeystrokeMgr>()?
                .AdviseKeyEventSink(client_id, &key_sink, true)?;
            thread_mgr
                .cast::<ITfSource>()?
                .AdviseSink(&ITfThreadMgrEventSink::IID, &thread_sink)?
        };
        let newly_active = {
            let mut state = self.state()?;
            state.thread_mgr = Some(thread_mgr);
            state.client_id = client_id;
            state.thread_sink_cookie = Some(cookie);
            state.forget_word();
            state.refresh_settings();
            !std::mem::replace(&mut state.active, true)
        };
        if newly_active {
            activity::enter();
        }
        Ok(())
    }
}

impl ITfKeyEventSink_Impl for TextService_Impl {
    fn OnSetFocus(&self, _foreground: BOOL) -> Result<()> {
        Ok(())
    }

    fn OnTestKeyDown(&self, context: Ref<'_, ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        self.handle_key(context, wparam, lparam, true, true)
    }

    fn OnTestKeyUp(&self, context: Ref<'_, ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        self.handle_key(context, wparam, lparam, false, true)
    }

    fn OnKeyDown(&self, context: Ref<'_, ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        self.handle_key(context, wparam, lparam, true, false)
    }

    fn OnKeyUp(&self, context: Ref<'_, ITfContext>, wparam: WPARAM, lparam: LPARAM) -> Result<BOOL> {
        self.handle_key(context, wparam, lparam, false, false)
    }

    fn OnPreservedKey(&self, _context: Ref<'_, ITfContext>, _guid: *const windows::core::GUID) -> Result<BOOL> {
        Ok(false.into())
    }
}

impl ITfThreadMgrEventSink_Impl for TextService_Impl {
    fn OnInitDocumentMgr(&self, _manager: Ref<'_, ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }

    fn OnUninitDocumentMgr(&self, _manager: Ref<'_, ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }

    fn OnSetFocus(&self, _focus: Ref<'_, ITfDocumentMgr>, _previous: Ref<'_, ITfDocumentMgr>) -> Result<()> {
        // A different text field: the engine's word no longer applies.
        self.state()?.forget_word();
        Ok(())
    }

    fn OnPushContext(&self, _context: Ref<'_, ITfContext>) -> Result<()> {
        Ok(())
    }

    fn OnPopContext(&self, _context: Ref<'_, ITfContext>) -> Result<()> {
        Ok(())
    }
}

impl ITfCompositionSink_Impl for TextService_Impl {
    fn OnCompositionTerminated(&self, _ec: u32, _composition: Ref<'_, ITfComposition>) -> Result<()> {
        // The application ended the composition (caret moved, field changed).
        if let Ok(mut state) = self.state.try_borrow_mut() {
            state.forget_word();
        }
        Ok(())
    }
}

/// Writes one [`Update`] into the document.
#[implement(ITfEditSession)]
struct EditSession {
    context: ITfContext,
    sink: ITfCompositionSink,
    composition: Rc<RefCell<Option<ITfComposition>>>,
    update: Update,
}

impl EditSession {
    fn selection_range(&self, ec: u32) -> Result<ITfRange> {
        let mut selection = [TF_SELECTION::default()];
        let mut fetched = 0;
        // SAFETY: `selection` and `fetched` are valid for the call.
        unsafe { self.context.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched)? };
        let [selection] = selection;
        ManuallyDrop::into_inner(selection.range).ok_or_else(|| Error::from(E_FAIL))
    }

    /// Removes `count` characters in front of the composition (or the caret).
    fn delete_before(&self, ec: u32, count: usize) -> Result<()> {
        let anchor = match self.composition.borrow().as_ref() {
            Some(composition) => {
                // SAFETY: valid composition object.
                unsafe { composition.GetRange()? }
            }
            None => self.selection_range(ec)?,
        };
        // SAFETY: `range` is a valid clone owned by this function.
        unsafe {
            let range = anchor.Clone()?;
            range.Collapse(ec, TF_ANCHOR_START)?;
            let mut moved = 0;
            range.ShiftStart(ec, -i32::try_from(count).unwrap_or(i32::MAX), &mut moved, null())?;
            range.SetText(ec, 0, &[])
        }
    }

    fn write(&self, ec: u32) -> Result<()> {
        let update = &self.update;
        if update.delete_before > 0 {
            self.delete_before(ec, update.delete_before)?;
        }
        let text: Vec<u16> = update.text.encode_utf16().collect();
        let existing = self.composition.borrow().clone();
        // SAFETY: all COM objects below are valid for the duration of the session.
        unsafe {
            if text.is_empty() {
                if let Some(composition) = existing {
                    composition.GetRange()?.SetText(ec, 0, &[])?;
                    composition.EndComposition(ec)?;
                }
                *self.composition.borrow_mut() = None;
                return Ok(());
            }
            let composition = match existing {
                Some(composition) => composition,
                None => {
                    let range = self.selection_range(ec)?;
                    let started = self
                        .context
                        .cast::<ITfContextComposition>()?
                        .StartComposition(ec, &range, &self.sink)?;
                    *self.composition.borrow_mut() = Some(started.clone());
                    started
                }
            };
            let range = composition.GetRange()?;
            range.SetText(ec, 0, &text)?;
            let caret = range.Clone()?;
            caret.Collapse(ec, TF_ANCHOR_END)?;
            let selection = TF_SELECTION {
                range: ManuallyDrop::new(Some(caret)),
                style: TF_SELECTIONSTYLE {
                    ase: TF_AE_NONE,
                    fInterimChar: false.into(),
                },
            };
            let moved = self.context.SetSelection(ec, &[selection]);
            if update.end {
                composition.EndComposition(ec)?;
                *self.composition.borrow_mut() = None;
            }
            moved
        }
    }
}

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        self.write(ec)
    }
}
