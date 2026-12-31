//! A local smoke test using the real Windows TSF manager and an ACP store.
use super::*;
use std::ptr::copy_nonoverlapping;
use windows::Win32::Foundation::{E_NOTIMPL, HWND, POINT, RECT, S_OK};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, FORMATETC, IDataObject,
};
use windows::Win32::UI::TextServices::*;
use windows::core::{GUID, HRESULT, IUnknown, PCWSTR, PWSTR, Ref};

#[implement(ITfCompositionSink)]
struct CompositionSink;

impl ITfCompositionSink_Impl for CompositionSink_Impl {
    fn OnCompositionTerminated(
        &self,
        _ec: u32,
        _composition: Ref<'_, ITfComposition>,
    ) -> Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct Model {
    text: Vec<u16>,
    selection: (i32, i32),
    deny_lock: bool,
}

#[implement(ITextStoreACP)]
struct Store {
    model: Rc<RefCell<Model>>,
    sink: RefCell<Option<ITextStoreACPSink>>,
}

impl Store {
    fn replace(&self, start: i32, end: i32, text: &PCWSTR, count: u32) -> Result<TS_TEXTCHANGE> {
        let mut model = self.model.borrow_mut();
        if start < 0 || end < start || end as usize > model.text.len() {
            return Err(TS_E_INVALIDPOS.into());
        }
        let units = if count == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(text.0, count as usize) }
        };
        model
            .text
            .splice(start as usize..end as usize, units.iter().copied());
        let next = start + count as i32;
        model.selection = (start, next);
        Ok(TS_TEXTCHANGE {
            acpStart: start,
            acpOldEnd: end,
            acpNewEnd: next,
        })
    }
}

impl ITextStoreACP_Impl for Store_Impl {
    fn AdviseSink(&self, _riid: *const GUID, punk: Ref<'_, IUnknown>, _mask: u32) -> Result<()> {
        self.sink.replace(Some(punk.ok()?.cast()?));
        Ok(())
    }
    fn UnadviseSink(&self, _sink: Ref<'_, IUnknown>) -> Result<()> {
        self.sink.take();
        Ok(())
    }
    fn RequestLock(&self, flags: u32) -> Result<HRESULT> {
        if self.model.borrow().deny_lock {
            return Ok(TS_E_SYNCHRONOUS);
        }
        let sink = self
            .sink
            .borrow()
            .clone()
            .ok_or_else(|| Error::from(E_FAIL))?;
        Ok(unsafe { sink.OnLockGranted(TEXT_STORE_LOCK_FLAGS(flags)) }
            .map_or_else(|e| e.code(), |_| S_OK))
    }
    fn GetStatus(&self) -> Result<TS_STATUS> {
        Ok(TS_STATUS::default())
    }
    fn QueryInsert(
        &self,
        start: i32,
        end: i32,
        _count: u32,
        result_start: *mut i32,
        result_end: *mut i32,
    ) -> Result<()> {
        unsafe {
            *result_start = start;
            *result_end = end;
        }
        Ok(())
    }
    fn GetSelection(
        &self,
        _index: u32,
        count: u32,
        selection: *mut TS_SELECTION_ACP,
        fetched: *mut u32,
    ) -> Result<()> {
        let (start, end) = self.model.borrow().selection;
        unsafe {
            *fetched = count.min(1);
            if count > 0 {
                *selection = TS_SELECTION_ACP {
                    acpStart: start,
                    acpEnd: end,
                    ..TS_SELECTION_ACP::default()
                };
            }
        }
        Ok(())
    }
    fn SetSelection(&self, count: u32, selection: *const TS_SELECTION_ACP) -> Result<()> {
        if count == 1 {
            let selection = unsafe { &*selection };
            self.model.borrow_mut().selection = (selection.acpStart, selection.acpEnd);
        }
        Ok(())
    }
    fn GetText(
        &self,
        start: i32,
        end: i32,
        text: PWSTR,
        capacity: u32,
        read: *mut u32,
        runs: *mut TS_RUNINFO,
        run_capacity: u32,
        run_count: *mut u32,
        next: *mut i32,
    ) -> Result<()> {
        let model = self.model.borrow();
        let limit = if end == -1 {
            model.text.len()
        } else {
            end as usize
        };
        let units = model
            .text
            .get(start as usize..limit)
            .ok_or_else(|| Error::from(TS_E_INVALIDPOS))?;
        let copied = if capacity == 0 {
            units.len()
        } else {
            units.len().min(capacity as usize)
        };
        unsafe {
            if capacity != 0 && copied != 0 {
                copy_nonoverlapping(units.as_ptr(), text.0, copied);
            }
            if !read.is_null() {
                *read = if capacity == 0 { 0 } else { copied as u32 };
            }
            if !run_count.is_null() {
                *run_count = u32::from(run_capacity > 0 && copied > 0);
            }
            if run_capacity > 0 && copied > 0 {
                *runs = TS_RUNINFO {
                    uCount: copied as u32,
                    r#type: TS_RT_PLAIN,
                };
            }
            *next = start + copied as i32;
        }
        Ok(())
    }
    fn SetText(
        &self,
        _flags: u32,
        start: i32,
        end: i32,
        text: &PCWSTR,
        count: u32,
    ) -> Result<TS_TEXTCHANGE> {
        self.replace(start, end, text, count)
    }
    fn InsertTextAtSelection(
        &self,
        flags: u32,
        text: &PCWSTR,
        count: u32,
        out_start: *mut i32,
        out_end: *mut i32,
        change: *mut TS_TEXTCHANGE,
    ) -> Result<()> {
        let (start, end) = self.model.borrow().selection;
        let result = if flags & TS_IAS_QUERYONLY != 0 {
            TS_TEXTCHANGE {
                acpStart: start,
                acpOldEnd: end,
                acpNewEnd: end,
            }
        } else {
            self.replace(start, end, text, count)?
        };
        unsafe {
            if !out_start.is_null() {
                *out_start = result.acpStart;
            }
            if !out_end.is_null() {
                *out_end = result.acpNewEnd;
            }
            if !change.is_null() {
                *change = result;
            }
        }
        Ok(())
    }
    fn GetEndACP(&self) -> Result<i32> {
        Ok(self.model.borrow().text.len() as i32)
    }
    fn GetActiveView(&self) -> Result<u32> {
        Ok(0)
    }
    fn RequestSupportedAttrs(&self, _flags: u32, _count: u32, _attrs: *const GUID) -> Result<()> {
        Ok(())
    }
    fn RequestAttrsAtPosition(
        &self,
        _pos: i32,
        _count: u32,
        _attrs: *const GUID,
        _flags: u32,
    ) -> Result<()> {
        Ok(())
    }
    fn RetrieveRequestedAttrs(
        &self,
        _count: u32,
        _attrs: *mut TS_ATTRVAL,
        fetched: *mut u32,
    ) -> Result<()> {
        unsafe {
            *fetched = 0;
        }
        Ok(())
    }
    fn GetFormattedText(&self, _acpstart: i32, _acpend: i32) -> windows_core::Result<IDataObject> {
        Err(E_NOTIMPL.into())
    }
    fn GetEmbedded(
        &self,
        _acppos: i32,
        _rguidservice: *const windows_core::GUID,
        _riid: *const windows_core::GUID,
    ) -> windows_core::Result<windows_core::IUnknown> {
        Err(E_NOTIMPL.into())
    }
    fn QueryInsertEmbedded(
        &self,
        _pguidservice: *const windows_core::GUID,
        _pformatetc: *const FORMATETC,
    ) -> windows_core::Result<windows_core::BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn InsertEmbedded(
        &self,
        _dwflags: u32,
        _acpstart: i32,
        _acpend: i32,
        _pdataobject: windows_core::Ref<IDataObject>,
    ) -> windows_core::Result<TS_TEXTCHANGE> {
        Err(E_NOTIMPL.into())
    }
    fn InsertEmbeddedAtSelection(
        &self,
        _dwflags: u32,
        _pdataobject: windows_core::Ref<IDataObject>,
        _pacpstart: *mut i32,
        _pacpend: *mut i32,
        _pchange: *mut TS_TEXTCHANGE,
    ) -> windows_core::Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn RequestAttrsTransitioningAtPosition(
        &self,
        _acppos: i32,
        _cfilterattrs: u32,
        _pafilterattrs: *const windows_core::GUID,
        _dwflags: u32,
    ) -> windows_core::Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn FindNextAttrTransition(
        &self,
        _acpstart: i32,
        _acphalt: i32,
        _cfilterattrs: u32,
        _pafilterattrs: *const windows_core::GUID,
        _dwflags: u32,
        _pacpnext: *mut i32,
        _pffound: *mut windows_core::BOOL,
        _plfoundoffset: *mut i32,
    ) -> windows_core::Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetACPFromPoint(
        &self,
        _vcview: u32,
        _ptscreen: *const POINT,
        _dwflags: u32,
    ) -> windows_core::Result<i32> {
        Err(E_NOTIMPL.into())
    }
    fn GetTextExt(
        &self,
        _vcview: u32,
        _acpstart: i32,
        _acpend: i32,
        _prc: *mut RECT,
        _pfclipped: *mut windows_core::BOOL,
    ) -> windows_core::Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetScreenExt(&self, _vcview: u32) -> windows_core::Result<RECT> {
        Err(E_NOTIMPL.into())
    }
    fn GetWnd(&self, _vcview: u32) -> windows_core::Result<HWND> {
        Err(E_NOTIMPL.into())
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Manager(ITfThreadMgr);
impl Drop for Manager {
    fn drop(&mut self) {
        let _ = unsafe { self.0.Deactivate() };
    }
}

#[test]
fn windows_text_store_replaces_selection_updates_word_and_releases_native_key() -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
    let _apartment = Apartment;
    let mgr: ITfThreadMgr =
        unsafe { CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER) }?;
    let client_id = unsafe { mgr.Activate() }?;
    let mgr = Manager(mgr);
    let doc = unsafe { mgr.0.CreateDocumentMgr() }?;
    let model = Rc::new(RefCell::new(Model {
        text: "prefix old suffix".encode_utf16().collect(),
        selection: (7, 10),
        deny_lock: false,
    }));
    let store: ITextStoreACP = Store {
        model: Rc::clone(&model),
        sink: RefCell::new(None),
    }
    .into();
    let mut context = None;
    let mut store_cookie = 0;
    unsafe { doc.CreateContext(client_id, 0, &store, &mut context, &mut store_cookie) }?;
    let context = context.ok_or_else(|| Error::from(E_FAIL))?;
    unsafe { doc.Push(&context) }?;

    let sink: ITfCompositionSink = CompositionSink.into();
    let generation = Rc::new(Cell::new(0));
    let mut target = EditTarget {
        client_id,
        context,
        composition: None,
    };
    let replace = |text: &str| Update::Replace {
        preceding: String::new(),
        text: text.into(),
        end: false,
    };
    let read = || String::from_utf16_lossy(&model.borrow().text);

    let started = target.apply(sink.clone(), replace("v"), vec![], Rc::clone(&generation));
    assert!(started.eats(true));
    assert_eq!(read(), "prefix v suffix");
    assert_eq!(model.borrow().selection, (8, 8));
    target.composition = started.composition;

    let expected = || "v".encode_utf16().collect();
    model.borrow_mut().deny_lock = true;
    let denied = target.apply(
        sink.clone(),
        replace("việt"),
        expected(),
        Rc::clone(&generation),
    );
    assert!(!denied.eats(true));
    assert_eq!(read(), "prefix v suffix");
    model.borrow_mut().deny_lock = false;

    let changed = target.apply(
        sink.clone(),
        replace("việt"),
        expected(),
        Rc::clone(&generation),
    );
    assert!(changed.eats(true));
    assert_eq!(read(), "prefix việt suffix");
    target.composition = changed.composition;

    let restored = target.apply(
        sink.clone(),
        Update::Replace {
            preceding: " ".into(),
            text: " Việt".into(),
            end: false,
        },
        "việt".encode_utf16().collect(),
        Rc::clone(&generation),
    );
    assert!(restored.eats(true));
    assert_eq!(read(), "prefix Việt suffix");
    target.composition = restored.composition;

    let done = target.apply(sink.clone(), Update::Commit, vec![], Rc::clone(&generation));
    assert!(done.complete && done.composition.is_none());
    assert!(!done.eats(false));
    target.composition = None;
    let mismatched = target.apply(
        sink,
        Update::Replace {
            preceding: "việt".into(),
            text: "wrong".into(),
            end: true,
        },
        vec![],
        generation,
    );
    assert!(!mismatched.eats(true));
    assert_eq!(read(), "prefix Việt suffix");
    unsafe { doc.Pop(TF_POPF_ALL) }?;
    Ok(())
}
