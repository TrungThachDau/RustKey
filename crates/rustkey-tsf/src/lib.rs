//! Text Services Framework (IME) front end of RustKey.
//!
//! `rustkey_tsf.dll` is an in-process COM server. Once registered
//! (`regsvr32 rustkey_tsf.dll`, or `rustkey.exe --install-ime`) RustKey shows
//! up as a keyboard in the Windows language bar. While it is the active
//! keyboard of an application, the word being typed is a TSF composition
//! edited by the engine, instead of the tray process replaying keystrokes
//! with `SendInput`.

mod activity;
mod edit;
mod registry;
mod service;
mod session;
mod store;
mod tray;

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, HMODULE, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

pub use session::{KeyResult, Session, Update};

use service::{LIVE_OBJECTS, TextService};

static MODULE: AtomicIsize = AtomicIsize::new(0);
static SERVER_LOCKS: AtomicUsize = AtomicUsize::new(0);

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let service: IUnknown = TextService::new().into();
        // SAFETY: COM passes valid pointers for `iid` and `object`.
        unsafe { service.query(iid, object).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            SERVER_LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            SERVER_LOCKS.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

/// DLL entry point; remembers the module handle for registration.
///
/// # Safety
/// Called by the loader with valid arguments.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: HMODULE, _reason: u32, _reserved: *mut c_void) -> BOOL {
    MODULE.store(module.0 as isize, Ordering::SeqCst);
    BOOL::from(true)
}

/// Returns the class factory of the text service.
///
/// # Safety
/// `clsid`, `iid` and `object` must be valid pointers (guaranteed by COM).
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    if clsid.is_null() || iid.is_null() || object.is_null() {
        return E_POINTER;
    }
    // SAFETY: checked for null above.
    unsafe {
        if *clsid != registry::CLSID_RUSTKEY {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory.into();
        factory.query(iid, object)
    }
}

/// Tells COM whether the DLL can be unloaded.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LIVE_OBJECTS.load(Ordering::SeqCst) == 0 && SERVER_LOCKS.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

/// Registers the COM class and the keyboard profile (needs administrator rights).
#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    let module = HMODULE(MODULE.load(Ordering::SeqCst) as *mut c_void);
    registry::register(&registry::module_path(module)).into()
}

/// Removes the registration made by [`DllRegisterServer`].
#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    registry::unregister().into()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use windows::Win32::UI::TextServices::{
        ITfTextInputProcessor, ITfTextInputProcessorEx, TF_TMAE_CONSOLE,
    };

    #[test]
    fn factory_should_create_text_service_and_track_its_lifetime() {
        let mut object = std::ptr::null_mut();
        // SAFETY: valid pointers to a GUID constant and a local out pointer.
        let status = unsafe {
            DllGetClassObject(&registry::CLSID_RUSTKEY, &IClassFactory::IID, &mut object)
        };
        assert_eq!(status, S_OK);
        // SAFETY: `object` is an owned IClassFactory pointer returned above.
        let factory = unsafe { IClassFactory::from_raw(object) };
        let service: ITfTextInputProcessor = unsafe { factory.CreateInstance(None) }.unwrap();
        assert_eq!(DllCanUnloadNow(), S_FALSE);
        {
            let extended = service.cast::<ITfTextInputProcessorEx>().unwrap();
            // A console activation must return before accessing its thread manager.
            unsafe { extended.ActivateEx(None, 0, TF_TMAE_CONSOLE) }.unwrap();
        }
        drop(service);
        assert_eq!(DllCanUnloadNow(), S_OK);
    }

    #[test]
    fn class_object_should_reject_unknown_clsid() {
        let mut object = std::ptr::null_mut();
        let unknown = GUID::from_u128(1);
        // SAFETY: valid pointers to a GUID constant and a local out pointer.
        let status = unsafe { DllGetClassObject(&unknown, &IClassFactory::IID, &mut object) };
        assert_eq!(status, CLASS_E_CLASSNOTAVAILABLE);
    }
}
