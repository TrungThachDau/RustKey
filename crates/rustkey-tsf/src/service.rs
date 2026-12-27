//! The COM text service: key handling and composition editing.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::ptr::null;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use rustkey_engine::KeyInput;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CAPITAL,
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

/// How long a re-sent key is expected back before its guard is dropped.
const REPLAY_TIMEOUT: Duration = Duration::from_millis(500);
/// Upper bound of re-sent keys in flight at the same time.
const MAX_REPLAYS: usize = 16;

#[derive(Clone)]
struct Pending {
    key: u16,
    down: bool,
    context: Option<usize>,
    settings_stamp: Option<SystemTime>,
    ime_enabled: bool,
    result: KeyResult,
    session: Session,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum EditProgress {
    #[default]
    Untouched,
    Mutated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApplyOutcome {
    Applied,
    FailedBeforeMutation,
    FailedAfterMutation,
}

#[derive(Clone, Copy, Debug)]
struct ReplayGuard {
    key: u16,
    down: bool,
    at: Instant,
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
    composition_context: Option<usize>,
    active_thread: Option<u32>,
    composition_marker: bool,
    /// Preview from `OnTestKey*`, committed only by the matching `OnKey*`.
    pending: Option<Pending>,
    /// Keys re-sent by this service that must reach the application untouched.
    /// One entry per key in flight, so concurrent replays cannot evict each
    /// other and be re-sent forever.
    replays: VecDeque<ReplayGuard>,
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
            composition_context: None,
            active_thread: None,
            composition_marker: false,
            replays: VecDeque::new(),
        }
    }

    /// Re-reads the settings if the tray process or the settings window
    /// changed them. Typing mode is observed immediately; engine configuration
    /// is still deferred until the composition ends.
    fn refresh_settings(&mut self) {
        let stamp = store::settings_modified();
        if stamp != self.settings_stamp {
            let settings = store::load_settings();
            self.ime_enabled = settings.ime_enabled_for(self.executable.as_deref());
            if !self.session.is_composing() {
                self.settings_stamp = stamp;
                let macros = store::load_macros();
                self.session.reload(settings.config, macros);
            }
        }
    }

    fn forget_word(&mut self) {
        self.composition = None;
        self.composition_context = None;
        self.pending = None;
        self.session.reset();
    }
}

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfCompositionSink
)]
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

    fn plan(
        &self,
        key: u16,
        down: bool,
        context: Option<usize>,
        test: bool,
    ) -> Result<Option<Pending>> {
        let mut state = self.state()?;
        state.refresh_settings();
        let pending = state.pending.take();
        if let Some(pending) = pending
            && pending.key == key
            && pending.down == down
            && pending.context == context
            && pending.settings_stamp == state.settings_stamp
            && pending.ime_enabled == state.ime_enabled
        {
            if test {
                state.pending = Some(pending.clone());
            }
            return Ok(Some(pending));
        }
        if !state.ime_enabled && !state.session.is_composing() {
            return Ok(None);
        }

        let mut next = state.session.clone();
        let result = if state.ime_enabled {
            // SAFETY: GetKeyState has no memory safety requirements.
            let caps_lock = unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) } & 1 != 0;
            next.key(KeyInput {
                key,
                down,
                caps_lock,
            })
        } else {
            KeyResult {
                eaten: true,
                update: next.finish(),
                replay: true,
                replay_to_hook: true,
                ..KeyResult::default()
            }
        };
        let pending = Pending {
            key,
            down,
            context,
            settings_stamp: state.settings_stamp,
            ime_enabled: state.ime_enabled,
            result,
            session: next,
        };
        if !pending.result.eaten {
            // TSF invokes `OnKey*` only for keys claimed by `OnTestKey*`. A key
            // left to the application changes no document text, so the session
            // advances now instead of swallowing and re-sending the key.
            state.session = pending.session.clone();
            drop(state);
            notify(&pending.result);
            return Ok(Some(pending));
        }
        if test {
            state.pending = Some(pending.clone());
        }
        Ok(Some(pending))
    }

    fn reset_word(&self) -> Result<()> {
        let marker = {
            let mut state = self.state()?;
            state.forget_word();
            if state.composition_marker {
                state.composition_marker = false;
                state.active_thread
            } else {
                None
            }
        };
        if let Some(thread) = marker {
            activity::leave_composition(thread);
        }
        Ok(())
    }

    fn sync_composition_marker(&self, desired: bool) -> Result<()> {
        let change = {
            let mut state = self.state()?;
            if state.composition_marker == desired {
                None
            } else {
                state.composition_marker = desired;
                state.active_thread.map(|thread| (thread, desired))
            }
        };
        if let Some((thread, true)) = change {
            activity::enter_composition(thread);
        } else if let Some((thread, false)) = change {
            activity::leave_composition(thread);
        }
        Ok(())
    }

    fn consume_replay(&self, key: u16, down: bool) -> Result<bool> {
        let mut state = self.state()?;
        state
            .replays
            .retain(|guard| guard.at.elapsed() <= REPLAY_TIMEOUT);
        let Some(index) = state
            .replays
            .iter()
            .position(|guard| guard.key == key && guard.down == down)
        else {
            return Ok(false);
        };
        state.replays.remove(index);
        Ok(true)
    }

    fn replay(&self, key: u16, lparam: LPARAM, down: bool, to_hook: bool) -> Result<()> {
        if to_hook {
            replay_key(key, lparam, down, true);
            return Ok(());
        }
        {
            let mut state = self.state()?;
            if state.replays.len() >= MAX_REPLAYS {
                state.replays.pop_front();
            }
            state.replays.push_back(ReplayGuard {
                key,
                down,
                at: Instant::now(),
            });
        }
        if replay_key(key, lparam, down, false) == 0 {
            self.state()?.replays.pop_back();
        }
        Ok(())
    }

    fn commit(
        &self,
        pending: Pending,
        edit: Option<(Option<ITfComposition>, usize)>,
    ) -> Result<()> {
        let result = pending.result.clone();
        let desired = {
            let mut state = self.state()?;
            state.session = pending.session;
            if let Some((composition, context)) = edit {
                state.composition = composition;
                state.composition_context = Some(context);
                if !state.session.is_composing() {
                    state.composition_context = None;
                }
            }
            state.pending = None;
            state.composition.is_some()
        };
        self.sync_composition_marker(desired)?;
        notify(&result);
        Ok(())
    }
}

/// Reports a language switch or beep requested by the hotkey to the tray.
fn notify(result: &KeyResult) {
    if let Some(vietnamese) = result.language_changed {
        tray::language_changed(vietnamese);
    }
    if result.beep {
        tray::beep();
    }
}

struct AppliedEdit {
    outcome: ApplyOutcome,
    composition: Option<ITfComposition>,
    context: usize,
}

fn context_id(context: &ITfContext) -> usize {
    context.as_raw() as usize
}

fn apply_outcome(edit_succeeded: bool, progress: EditProgress) -> ApplyOutcome {
    if edit_succeeded {
        ApplyOutcome::Applied
    } else if progress == EditProgress::Mutated {
        ApplyOutcome::FailedAfterMutation
    } else {
        ApplyOutcome::FailedBeforeMutation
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
        if self.consume_replay(key, down)? {
            return Ok(false.into());
        }
        let context_identity = context.as_ref().map(context_id);
        let Some(pending) = self.plan(key, down, context_identity, test)? else {
            return Ok(false.into());
        };
        let result = pending.result.clone();
        if test || !result.eaten {
            return Ok(result.eaten.into());
        }

        let mut edit = None;
        if let Some(update) = result.update.clone() {
            let Some(context) = context.as_ref() else {
                self.reset_word()?;
                return Ok(false.into());
            };
            let applied = self.apply(context, update);
            match applied.outcome {
                ApplyOutcome::Applied => edit = Some((applied.composition, applied.context)),
                ApplyOutcome::FailedBeforeMutation => return Ok(false.into()),
                ApplyOutcome::FailedAfterMutation => {
                    self.reset_word()?;
                    return Ok(true.into());
                }
            }
        }
        self.commit(pending, edit)?;
        if result.replay {
            self.replay(key, lparam, down, result.replay_to_hook)?;
        }
        Ok(result.eaten.into())
    }

    /// Mirrors `update` into the document with a synchronous edit session.
    fn apply(&self, context: &ITfContext, update: Update) -> AppliedEdit {
        let identity = context.as_raw() as usize;
        let (client_id, composition) = match self.state() {
            Ok(state) => (
                state.client_id,
                (state.composition_context == Some(identity))
                    .then(|| state.composition.clone())
                    .flatten(),
            ),
            Err(_) => {
                return AppliedEdit {
                    outcome: ApplyOutcome::FailedBeforeMutation,
                    composition: None,
                    context: identity,
                };
            }
        };
        let composition = Rc::new(RefCell::new(composition));
        let progress = Rc::new(Cell::new(EditProgress::Untouched));
        let edit: ITfEditSession = EditSession {
            context: context.clone(),
            sink: self.to_interface(),
            composition: Rc::clone(&composition),
            progress: Rc::clone(&progress),
            update,
        }
        .into();
        // SAFETY: `edit` and `context` are valid COM objects.
        let requested =
            unsafe { context.RequestEditSession(client_id, &edit, TF_ES_SYNC | TF_ES_READWRITE) };
        let outcome = apply_outcome(
            requested.is_ok_and(|result| result.is_ok()),
            progress.get(),
        );
        AppliedEdit {
            outcome,
            composition: composition.take(),
            context: identity,
        }
    }
}

impl Drop for TextService {
    fn drop(&mut self) {
        LIVE_OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Sends the key again so the application sees it after the document update.
fn replay_key(key: u16, lparam: LPARAM, down: bool, to_hook: bool) -> u32 {
    let bits = lparam.0 as u32;
    let scan = ((bits >> 16) & 0xFF) as u16;
    let extended = bits & (1 << 24) != 0;
    let mut flags = if extended {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(key),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: if to_hook { 0 } else { INJECTED_MARKER },
            },
        },
    };
    // SAFETY: a single, fully initialized INPUT structure.
    unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, thread_mgr: Ref<'_, ITfThreadMgr>, client_id: u32) -> Result<()> {
        self.ActivateEx(thread_mgr, client_id, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        let (thread_mgr, cookie, client_id, active_thread, composing, was_active) = {
            let mut state = self.state()?;
            state.forget_word();
            let was_active = std::mem::replace(&mut state.active, false);
            let composing = std::mem::replace(&mut state.composition_marker, false);
            (
                state.thread_mgr.take(),
                state.thread_sink_cookie.take(),
                state.client_id,
                state.active_thread.take(),
                composing,
                was_active,
            )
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
        if let Some(thread) = active_thread {
            if composing {
                activity::leave_composition(thread);
            }
            if was_active {
                activity::leave(thread);
            }
        }
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(
        &self,
        thread_mgr: Ref<'_, ITfThreadMgr>,
        client_id: u32,
        _flags: u32,
    ) -> Result<()> {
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
            state.composition_marker = false;
            state.refresh_settings();
            !std::mem::replace(&mut state.active, true)
        };
        if newly_active && let Some(thread) = activity::enter() {
            self.state()?.active_thread = Some(thread);
        }

        Ok(())
    }
}

impl ITfKeyEventSink_Impl for TextService_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        if !foreground.as_bool() {
            self.reset_word()?;
        }
        Ok(())
    }

    fn OnTestKeyDown(
        &self,
        context: Ref<'_, ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        self.handle_key(context, wparam, lparam, true, true)
    }

    fn OnTestKeyUp(
        &self,
        context: Ref<'_, ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        self.handle_key(context, wparam, lparam, false, true)
    }

    fn OnKeyDown(
        &self,
        context: Ref<'_, ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        self.handle_key(context, wparam, lparam, true, false)
    }

    fn OnKeyUp(
        &self,
        context: Ref<'_, ITfContext>,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Result<BOOL> {
        self.handle_key(context, wparam, lparam, false, false)
    }

    fn OnPreservedKey(
        &self,
        _context: Ref<'_, ITfContext>,
        _guid: *const windows::core::GUID,
    ) -> Result<BOOL> {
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

    fn OnSetFocus(
        &self,
        _focus: Ref<'_, ITfDocumentMgr>,
        _previous: Ref<'_, ITfDocumentMgr>,
    ) -> Result<()> {
        // A different text field: the engine's word no longer applies.
        self.reset_word()?;
        Ok(())
    }

    fn OnPushContext(&self, _context: Ref<'_, ITfContext>) -> Result<()> {
        Ok(())
    }

    fn OnPopContext(&self, context: Ref<'_, ITfContext>) -> Result<()> {
        let matches_composition = {
            let state = self.state()?;
            state.composition_context.is_some()
                && state.composition_context == context.as_ref().map(context_id)
        };
        if matches_composition {
            self.reset_word()?;
        }
        Ok(())
    }
}

impl ITfCompositionSink_Impl for TextService_Impl {
    fn OnCompositionTerminated(
        &self,
        _ec: u32,
        composition: Ref<'_, ITfComposition>,
    ) -> Result<()> {
        // The application ended the composition (caret moved, field changed).
        let matches_composition = self.state().ok().is_some_and(|state| {
            state.composition.as_ref().is_some_and(|current| {
                composition
                    .as_ref()
                    .is_some_and(|ended| current.as_raw() == ended.as_raw())
            })
        });
        if matches_composition {
            let _ = self.reset_word();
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
    progress: Rc<Cell<EditProgress>>,
    update: Update,
}

impl EditSession {
    fn selection_range(&self, ec: u32) -> Result<ITfRange> {
        let mut selection = [TF_SELECTION::default()];
        let mut fetched = 0;
        // SAFETY: `selection` and `fetched` are valid for the call.
        unsafe {
            self.context
                .GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched)?
        };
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
            range.ShiftStart(
                ec,
                -i32::try_from(count).unwrap_or(i32::MAX),
                &mut moved,
                null(),
            )?;
            range.SetText(ec, 0, &[])?;
            self.progress.set(EditProgress::Mutated);
            Ok(())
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
                    let range = composition.GetRange()?;
                    range.SetText(ec, 0, &[])?;
                    self.progress.set(EditProgress::Mutated);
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
                    self.progress.set(EditProgress::Mutated);
                    *self.composition.borrow_mut() = Some(started.clone());
                    started
                }
            };
            let range = composition.GetRange()?;
            range.SetText(ec, 0, &text)?;
            self.progress.set(EditProgress::Mutated);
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
        let result = self.write(ec);
        if result.is_err() && self.progress.get() == EditProgress::Mutated {
            if let Some(composition) = self.composition.borrow().clone() {
                // SAFETY: the composition was created in this edit session.
                unsafe {
                    let _ = composition.EndComposition(ec);
                }
            }
            *self.composition.borrow_mut() = None;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustkey_engine::keys::{KEY_B, KEY_LEFT_CONTROL, KEY_LEFT_SHIFT, KEY_V};
    use rustkey_engine::{Config, MacroTable};

    fn ime_service() -> TextService {
        let service = TextService::new();
        let mut state = service.state.borrow_mut();
        state.ime_enabled = true;
        state.session = Session::new(Config::default(), MacroTable::default());
        drop(state);
        service
    }

    fn preview(service: &TextService, key: u16) -> Pending {
        match service.plan(key, true, Some(1), true) {
            Ok(Some(pending)) => pending,
            Ok(None) => panic!("IME planning unexpectedly returned no result"),
            Err(error) => panic!("IME planning failed: {error}"),
        }
    }

    fn consumed_replay(service: &TextService, key: u16) -> bool {
        match service.consume_replay(key, true) {
            Ok(consumed) => consumed,
            Err(error) => panic!("replay lookup failed: {error}"),
        }
    }

    fn guard(service: &TextService, key: u16) {
        service.state.borrow_mut().replays.push_back(ReplayGuard {
            key,
            down: true,
            at: Instant::now(),
        });
    }

    #[test]
    fn test_key_preview_does_not_advance_live_session() {
        let service = ime_service();

        let pending = preview(&service, KEY_V);

        assert!(pending.result.eaten);
        assert!(!service.state.borrow().session.is_composing());
    }

    #[test]
    fn abandoned_preview_does_not_seed_the_next_preview() {
        let service = ime_service();
        preview(&service, KEY_V);

        let mut pending = preview(&service, KEY_B);

        assert_eq!(
            pending.session.finish().map(|update| update.text),
            Some("b".into())
        );
    }

    #[test]
    fn hook_handoff_commits_composition_and_replays_without_marker() {
        let service = ime_service();
        {
            let mut state = service.state.borrow_mut();
            state.session.key(KeyInput::down(KEY_V));
            state.ime_enabled = false;
        }

        let pending = preview(&service, KEY_B);

        assert!(pending.result.replay_to_hook);
        assert_eq!(
            pending.result.update.map(|update| update.text),
            Some("v".into())
        );
    }

    #[test]
    fn pass_through_modifier_is_left_to_the_application() {
        let service = ime_service();

        let pending = preview(&service, KEY_LEFT_SHIFT);

        assert!(!pending.result.eaten && !pending.result.replay);
    }

    #[test]
    fn pass_through_modifier_advances_the_session_during_the_test_call() {
        let service = ime_service();
        preview(&service, KEY_LEFT_SHIFT);

        let pending = preview(&service, KEY_V);

        assert_eq!(
            pending.result.update.map(|update| update.text),
            Some("V".into())
        );
    }

    #[test]
    fn replay_guard_is_consumed_once() {
        let service = ime_service();
        guard(&service, KEY_V);

        assert!(consumed_replay(&service, KEY_V));
        assert!(!consumed_replay(&service, KEY_V));
    }

    #[test]
    fn concurrent_replays_are_each_recognized() {
        let service = ime_service();
        guard(&service, KEY_LEFT_CONTROL);
        guard(&service, KEY_LEFT_SHIFT);

        assert!(consumed_replay(&service, KEY_LEFT_CONTROL) && consumed_replay(&service, KEY_LEFT_SHIFT));
    }

    #[test]
    fn failed_request_before_mutation_allows_the_original_key() {
        assert_eq!(
            apply_outcome(false, EditProgress::Untouched),
            ApplyOutcome::FailedBeforeMutation
        );
    }

    #[test]
    fn failed_edit_after_mutation_does_not_replay_the_original_key() {
        assert_eq!(
            apply_outcome(false, EditProgress::Mutated),
            ApplyOutcome::FailedAfterMutation
        );
    }
}
