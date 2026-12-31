//! The COM text service and its per-context life cycle.

use std::cell::{Cell, RefCell, RefMut};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use rustkey_engine::{Config, KeyInput, MacroTable, Modifiers};
use windows::Win32::Foundation::{E_FAIL, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CAPITAL, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::TextServices::{
    GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED, ITfCompartmentMgr,
    ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl, ITfContext, ITfDocumentMgr,
    ITfEditRecord, ITfKeyEventSink, ITfKeyEventSink_Impl, ITfKeystrokeMgr, ITfSource,
    ITfTextEditSink, ITfTextEditSink_Impl, ITfTextInputProcessor_Impl, ITfTextInputProcessorEx,
    ITfTextInputProcessorEx_Impl, ITfThreadMgr, ITfThreadMgrEventSink, ITfThreadMgrEventSink_Impl,
    TF_GTP_INCL_TEXT, TF_TMAE_CONSOLE, TF_TMAE_SECUREMODE, TS_SD_READONLY,
};
use windows::core::{BOOL, Error, IUnknownImpl, Interface, Ref, Result, implement};

use crate::activity::ThreadMarker;
use crate::edit::{self, EditTarget};
use crate::registry::CLSID_RUSTKEY;
use crate::session::{KeyResult, Session};
use crate::{activity, store, tray};

pub static LIVE_OBJECTS: AtomicUsize = AtomicUsize::new(0);

struct Subscription {
    source: ITfSource,
    cookie: u32,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: this is the source that returned the cookie.
        let _ = unsafe { self.source.UnadviseSink(self.cookie) };
    }
}

struct Activation {
    manager: ITfThreadMgr,
    keys: ITfKeystrokeMgr,
    client_id: u32,
    _documents: Subscription,
}

impl Drop for Activation {
    fn drop(&mut self) {
        // SAFETY: this activation advised the key sink on this manager.
        let _ = unsafe { self.keys.UnadviseKeyEventSink(self.client_id) };
    }
}

struct ContextWatch {
    context: ITfContext,
    _edits: Option<Subscription>,
}

struct State {
    activation: Option<Activation>,
    focused: Option<ThreadMarker>,
    context: Option<ContextWatch>,
    composition: Option<ITfComposition>,
    composing: Option<ThreadMarker>,
    // TSF may change focus or terminate a composition reentrantly while we edit.
    generation: Rc<Cell<u64>>,
    session: Session,
    revision: [Option<SystemTime>; 2],
    pending_config: Option<(Config, MacroTable)>,
    executable: Option<String>,
    ime_enabled: bool,
}

impl State {
    fn new() -> Self {
        let revision = store::revision();
        let settings = store::load_settings();
        let executable = std::env::current_exe()
            .ok()
            .map(|path| path.to_string_lossy().to_lowercase());
        let ime_enabled = settings.ime_enabled_for(executable.as_deref());
        Self {
            activation: None,
            focused: None,
            context: None,
            composition: None,
            composing: None,
            generation: Rc::new(Cell::new(0)),
            session: Session::new(settings.config, store::load_macros()),
            revision,
            pending_config: None,
            executable,
            ime_enabled,
        }
    }

    fn refresh_settings(&mut self) {
        let revision = store::revision();
        if self.revision != revision {
            let settings = store::load_settings();
            self.ime_enabled = settings.ime_enabled_for(self.executable.as_deref());
            self.pending_config = Some((settings.config, store::load_macros()));
            self.revision = revision;
        }
        if self.composition.is_none()
            && let Some((config, macros)) = self.pending_config.take()
        {
            self.session.reload(config, macros);
        }
    }

    fn set_composition(&mut self, composition: Option<ITfComposition>) {
        self.composition = composition;
        if self.composition.is_none() {
            self.composing = None;
        } else if self.composing.is_none() {
            self.composing = ThreadMarker::composing();
        }
    }

    fn target(&self) -> Option<EditTarget> {
        Some(EditTarget {
            client_id: self.activation.as_ref()?.client_id,
            context: self.context.as_ref()?.context.clone(),
            composition: self.composition.clone(),
        })
    }

    fn reset(&mut self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.session.reset();
        self.set_composition(None);
    }

    fn detach_context(&mut self) -> (Option<EditTarget>, Option<ContextWatch>) {
        let target = self.target();
        self.reset();
        (target, self.context.take())
    }
}

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfTextEditSink,
    ITfCompositionSink
)]
pub struct TextService {
    state: RefCell<State>,
    handling_key: Cell<bool>,
}

impl TextService {
    pub fn new() -> Self {
        LIVE_OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self {
            state: RefCell::new(State::new()),
            handling_key: Cell::new(false),
        }
    }

    fn state(&self) -> Result<RefMut<'_, State>> {
        self.state.try_borrow_mut().map_err(|_| Error::from(E_FAIL))
    }
}

impl Drop for TextService {
    fn drop(&mut self) {
        LIVE_OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

struct KeyGuard<'a>(&'a Cell<bool>);

impl Drop for KeyGuard<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

impl TextService_Impl {
    fn finish(&self, target: Option<EditTarget>) {
        if let Some(target) = target {
            target.finish(self.to_interface());
        }
    }

    fn unbind_context(&self) -> Result<()> {
        let (target, context) = self.state()?.detach_context();
        // Unadvising or ending a composition can call back into the service.
        drop(context);
        self.finish(target);
        Ok(())
    }

    fn bind_context(&self, context: &ITfContext) -> Result<bool> {
        if self
            .state()?
            .context
            .as_ref()
            .is_some_and(|watch| &watch.context == context)
        {
            return Ok(true);
        }
        self.unbind_context()?;
        let generation = self.state()?.generation.get();
        let edits = context.cast::<ITfSource>().ok().and_then(|source| {
            let sink: ITfTextEditSink = self.to_interface();
            // SAFETY: the source and sink are valid for the call.
            let cookie = unsafe { source.AdviseSink(&ITfTextEditSink::IID, &sink) }.ok()?;
            Some(Subscription { source, cookie })
        });
        let mut state = self.state()?;
        if state.activation.is_none() || state.generation.get() != generation {
            return Ok(false);
        }
        state.context = Some(ContextWatch {
            context: context.clone(),
            _edits: edits,
        });
        Ok(true)
    }

    fn test_key(&self, context: Ref<'_, ITfContext>) -> Result<BOOL> {
        if context.is_none() || self.handling_key.get() {
            return Ok(false.into());
        }
        let mut state = self.state()?;
        state.refresh_settings();
        // Request the real callback even for modifiers and native actions.
        // Returning TRUE here does not eat the key: OnKey* makes that decision.
        Ok(
            (state.activation.is_some() && (state.ime_enabled || state.composition.is_some()))
                .into(),
        )
    }

    fn handle_key(&self, context: Ref<'_, ITfContext>, key: WPARAM, down: bool) -> Result<BOOL> {
        let (Some(context), Ok(key)) = (context.as_ref(), u16::try_from(key.0)) else {
            return Ok(false.into());
        };
        if !self.test_key(Ref::from(context))?.as_bool() || self.handling_key.replace(true) {
            return Ok(false.into());
        }
        let _guard = KeyGuard(&self.handling_key);
        if !self.bind_context(context)? {
            return Ok(false.into());
        }

        if context_disabled(context) {
            self.unbind_context()?;
            return Ok(false.into());
        }

        let (target, generation, expected, result) = {
            let mut state = self.state()?;
            let Some(target) = state.target() else {
                return Ok(false.into());
            };
            let expected = state.session.text().encode_utf16().collect();
            let result = if state.ime_enabled {
                if Modifiers::from_key(key).is_none() {
                    state.session.sync_modifiers(current_modifiers());
                }
                // SAFETY: GetKeyState has no memory safety requirements.
                let caps_lock = unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) } & 1 != 0;
                state.session.key(KeyInput {
                    key,
                    down,
                    caps_lock,
                })
            } else {
                // A composition started before the user switched to Hook.
                // Commit it, then let the original key continue untouched.
                let update = state.session.finish();
                KeyResult {
                    update,
                    ..KeyResult::default()
                }
            };
            (target, Rc::clone(&state.generation), expected, result)
        };

        let KeyResult {
            eaten,
            update,
            language_changed,
            beep,
        } = result;
        let eaten = if let Some(update) = update {
            let revision = generation.get();
            let applied = target.apply(self.to_interface(), update, expected, generation);
            let eat_key = applied.eats(eaten);
            // A host can terminate a just-created composition before the
            // edit returns, before it was visible to OnCompositionTerminated.
            let live = applied.composition.as_ref().is_none_or(|composition| {
                // SAFETY: GetRange needs no edit cookie.
                unsafe { composition.GetRange() }.is_ok()
            });
            let mut state = self.state()?;
            let same_context = state.generation.get() == revision;
            if applied.complete && same_context && live {
                state.set_composition(applied.composition);
            } else {
                if same_context {
                    state.reset();
                }
                drop(state);
                // Failed SetText/selection/lock, or a focus change mid-edit:
                // never retry the text change against a different selection.
                self.finish(Some(EditTarget {
                    composition: applied.composition,
                    ..target
                }));
            }
            eat_key
        } else {
            eaten
        };

        if let Some(vietnamese) = language_changed {
            tray::language_changed(vietnamese);
        }
        if beep {
            tray::beep();
        }
        Ok(eaten.into())
    }
}

fn current_modifiers() -> Modifiers {
    let mut modifiers = Modifiers::NONE;
    // SAFETY: GetKeyState has no memory safety requirements.
    unsafe {
        for (key, modifier) in [
            (VK_SHIFT, Modifiers::SHIFT),
            (VK_CONTROL, Modifiers::CONTROL),
            (VK_MENU, Modifiers::ALT),
            (VK_LWIN, Modifiers::META),
            (VK_RWIN, Modifiers::META),
        ] {
            if GetKeyState(i32::from(key.0)) < 0 {
                modifiers.insert(modifier);
            }
        }
    }
    modifiers
}

fn context_disabled(context: &ITfContext) -> bool {
    // SAFETY: querying the status and compartments does not edit the document.
    unsafe {
        context
            .GetStatus()
            .is_ok_and(|status| status.dwDynamicFlags & TS_SD_READONLY != 0)
            || context.cast::<ITfCompartmentMgr>().is_ok_and(|manager| {
                [
                    GUID_COMPARTMENT_KEYBOARD_DISABLED,
                    GUID_COMPARTMENT_EMPTYCONTEXT,
                ]
                .iter()
                .any(|id| {
                    manager
                        .GetCompartment(id)
                        .and_then(|compartment| compartment.GetValue())
                        .is_ok_and(|value| i32::try_from(&value).is_ok_and(|flag| flag != 0))
                })
            })
    }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, thread_mgr: Ref<'_, ITfThreadMgr>, client_id: u32) -> Result<()> {
        self.ActivateEx(thread_mgr, client_id, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        let (target, context, activation) = {
            let mut state = self.state()?;
            state.focused = None;
            let (target, context) = state.detach_context();
            (target, context, state.activation.take())
        };
        drop(context);
        self.finish(target);
        drop(activation);
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(
        &self,
        thread_mgr: Ref<'_, ITfThreadMgr>,
        client_id: u32,
        flags: u32,
    ) -> Result<()> {
        // Do not advise a key sink (or advertise an active marker) in a
        // console. The tray already falls back to the hook without a marker.
        if flags & (TF_TMAE_CONSOLE | TF_TMAE_SECUREMODE) != 0
            || activity::is_hook_only_host()
            || self.state()?.activation.is_some()
        {
            return Ok(());
        }
        let manager = thread_mgr.ok()?.clone();
        let keys = manager.cast::<ITfKeystrokeMgr>()?;
        let source = manager.cast::<ITfSource>()?;
        let documents: ITfThreadMgrEventSink = self.to_interface();
        let key_sink: ITfKeyEventSink = self.to_interface();
        // SAFETY: the subscriptions own their COM references and are undone on drop.
        let cookie = unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, &documents)? };
        let subscriptions = Subscription { source, cookie };
        unsafe { keys.AdviseKeyEventSink(client_id, &key_sink, true)? };
        // Advise can deliver OnSetFocus before our activation has been stored.
        let focused = unsafe { keys.GetForeground() }.is_ok_and(|clsid| clsid == CLSID_RUSTKEY);
        let mut state = self.state()?;
        state.activation = Some(Activation {
            manager,
            keys,
            client_id,
            _documents: subscriptions,
        });
        if focused {
            state.focused = ThreadMarker::focused();
        }
        Ok(())
    }
}

impl ITfKeyEventSink_Impl for TextService_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        if foreground.as_bool() {
            let mut state = self.state()?;
            if state.activation.is_some() && state.focused.is_none() {
                state.focused = ThreadMarker::focused();
            }
        } else {
            self.state()?.focused = None;
            self.unbind_context()?;
        }
        Ok(())
    }

    fn OnTestKeyDown(
        &self,
        context: Ref<'_, ITfContext>,
        _key: WPARAM,
        _flags: LPARAM,
    ) -> Result<BOOL> {
        self.test_key(context)
    }

    fn OnTestKeyUp(
        &self,
        context: Ref<'_, ITfContext>,
        _key: WPARAM,
        _flags: LPARAM,
    ) -> Result<BOOL> {
        self.test_key(context)
    }

    fn OnKeyDown(&self, context: Ref<'_, ITfContext>, key: WPARAM, _flags: LPARAM) -> Result<BOOL> {
        self.handle_key(context, key, true)
    }

    fn OnKeyUp(&self, context: Ref<'_, ITfContext>, key: WPARAM, _flags: LPARAM) -> Result<BOOL> {
        self.handle_key(context, key, false)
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
        focus: Ref<'_, ITfDocumentMgr>,
        previous: Ref<'_, ITfDocumentMgr>,
    ) -> Result<()> {
        if focus.as_ref() != previous.as_ref() {
            self.unbind_context()?;
        }
        Ok(())
    }

    fn OnPushContext(&self, context: Ref<'_, ITfContext>) -> Result<()> {
        let manager = self
            .state()?
            .activation
            .as_ref()
            .map(|active| active.manager.clone());
        if let (Some(manager), Some(context)) = (manager, context.as_ref()) {
            // SAFETY: the thread manager and context belong to this apartment.
            let is_top = unsafe { manager.GetFocus().and_then(|document| document.GetTop()) }
                .is_ok_and(|top| &top == context);
            if is_top {
                self.unbind_context()?;
            }
        }
        Ok(())
    }

    fn OnPopContext(&self, context: Ref<'_, ITfContext>) -> Result<()> {
        let is_bound = self
            .state()?
            .context
            .as_ref()
            .is_some_and(|watch| Some(&watch.context) == context.as_ref());
        if is_bound {
            self.unbind_context()?;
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
        let mut state = self.state()?;
        if composition.is_some() && state.composition.as_ref() == composition.as_ref() {
            // TSF already ended it. Do not send another edit request.
            state.reset();
        }
        Ok(())
    }
}

impl ITfTextEditSink_Impl for TextService_Impl {
    fn OnEndEdit(
        &self,
        context: Ref<'_, ITfContext>,
        read_cookie: u32,
        record: Ref<'_, ITfEditRecord>,
    ) -> Result<()> {
        if self.handling_key.get() {
            return Ok(());
        }
        let (target, expected) = {
            let state = self.state()?;
            (
                state.target(),
                state.session.text().encode_utf16().collect::<Vec<_>>(),
            )
        };
        let Some(target) = target.filter(|target| Some(&target.context) == context.as_ref()) else {
            return Ok(());
        };
        let Some(composition) = &target.composition else {
            if record.as_ref().is_some_and(selection_moved_without_text) {
                self.state()?.reset();
            }
            return Ok(());
        };
        // SAFETY: the edit sink's read cookie is valid for this context.
        let intact = unsafe { composition.GetRange() }
            .and_then(|range| {
                edit::matches_document(&target.context, read_cookie, &range, &expected)
            })
            .unwrap_or(false);
        if !intact {
            let mut state = self.state()?;
            if state.composition.as_ref() == Some(composition) {
                state.reset();
                drop(state);
                // TSF is notifying observers under a read lock; cleanup may be queued.
                self.finish(Some(target));
            }
        }
        Ok(())
    }
}

fn selection_moved_without_text(record: &ITfEditRecord) -> bool {
    // SAFETY: the edit record is valid for this OnEndEdit notification.
    unsafe {
        record
            .GetSelectionStatus()
            .is_ok_and(|changed| changed.as_bool())
            && record
                .GetTextAndPropertyUpdates(TF_GTP_INCL_TEXT, &[])
                .is_ok_and(|ranges| {
                    let mut fetched = 0;
                    ranges.Next(&mut [None], &mut fetched).is_ok() && fetched == 0
                })
    }
}
