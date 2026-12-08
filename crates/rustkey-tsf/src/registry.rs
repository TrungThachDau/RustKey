//! COM and TSF registration (`DllRegisterServer` / `DllUnregisterServer`).

use windows::Win32::Foundation::{ERROR_SUCCESS, HMODULE};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    HKEY_CLASSES_ROOT, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, GUID_TFCAT_TIP_KEYBOARD, ITfCategoryMgr,
    ITfInputProcessorProfileMgr,
};
use windows::core::{Error, GUID, HRESULT, PCWSTR, Result};

/// Class id of the text service.
pub const CLSID_RUSTKEY: GUID = GUID::from_u128(0x7e2c1f3a_5b0d_4e8a_9c61_3d5a8f2b7e10);
/// Profile (keyboard entry) of the text service.
const PROFILE_RUSTKEY: GUID = GUID::from_u128(0xa1d4b6c2_93e7_4f05_8b2a_6c0e9d31f7a4);
/// The keyboard is registered only under English (US) so it works without the
/// Vietnamese language installed.
const LANGUAGES: [u16; 1] = [0x0409];
/// Languages registered by older versions (English US too); cleaned up on (un)register.
const STALE_LANGUAGES: [u16; 2] = [0x0409, 0x042A];
const DESCRIPTION: &str = "RustKey";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn braced(guid: &GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        guid.data1,
        guid.data2,
        guid.data3,
        guid.data4[0],
        guid.data4[1],
        guid.data4[2],
        guid.data4[3],
        guid.data4[4],
        guid.data4[5],
        guid.data4[6],
        guid.data4[7],
    )
}

fn class_key() -> String {
    format!("CLSID\\{}", braced(&CLSID_RUSTKEY))
}

fn set_string(sub_key: &str, name: Option<&str>, value: &str) -> Result<()> {
    let sub_key = wide(sub_key);
    let name = name.map(wide);
    let data = wide(value);
    // SAFETY: all strings are null terminated and outlive the call; the data
    // size is given in bytes including the terminator.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CLASSES_ROOT,
            PCWSTR(sub_key.as_ptr()),
            name.as_ref().map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr())),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            u32::try_from(data.len() * 2).unwrap_or(0),
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(Error::from(HRESULT::from_win32(status.0)))
    }
}

/// Path of this DLL.
pub fn module_path(module: HMODULE) -> String {
    let mut buffer = [0u16; 1024];
    // SAFETY: the buffer is valid for the given length.
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    String::from_utf16_lossy(&buffer[..len.min(buffer.len())])
}

/// Initializes COM for the duration of a registration, if needed.
struct ComScope(bool);

impl ComScope {
    fn new() -> Self {
        // SAFETY: balanced by `CoUninitialize` in `drop` when it succeeded.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: matches the successful CoInitializeEx in `new`.
            unsafe { CoUninitialize() };
        }
    }
}

/// Registers the COM class and the keyboard profiles.
pub fn register(dll_path: &str) -> Result<()> {
    let class = class_key();
    set_string(&class, None, "RustKey Text Service")?;
    set_string(&format!("{class}\\InprocServer32"), None, dll_path)?;
    set_string(&format!("{class}\\InprocServer32"), Some("ThreadingModel"), "Apartment")?;

    let _com = ComScope::new();
    let description = wide(DESCRIPTION);
    let icon = wide(dll_path);
    // SAFETY: COM is initialized; the strings are valid UTF-16 slices.
    unsafe {
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        for language in STALE_LANGUAGES {
            let _ = profiles.UnregisterProfile(&CLSID_RUSTKEY, language, &PROFILE_RUSTKEY, 0);
        }
        for language in LANGUAGES {
            profiles.RegisterProfile(
                &CLSID_RUSTKEY,
                language,
                &PROFILE_RUSTKEY,
                &description[..description.len() - 1],
                &icon[..icon.len() - 1],
                0,
                HKL::default(),
                0,
                true,
                0,
            )?;
        }
        let categories: ITfCategoryMgr = CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        categories.RegisterCategory(&CLSID_RUSTKEY, &GUID_TFCAT_TIP_KEYBOARD, &CLSID_RUSTKEY)?;
    }
    Ok(())
}

/// Removes everything [`register`] created. Missing entries are ignored.
pub fn unregister() -> Result<()> {
    let _com = ComScope::new();
    // SAFETY: COM is initialized; the strings are valid.
    unsafe {
        if let Ok(profiles) =
            CoCreateInstance::<_, ITfInputProcessorProfileMgr>(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
        {
            for language in STALE_LANGUAGES {
                let _ = profiles.UnregisterProfile(&CLSID_RUSTKEY, language, &PROFILE_RUSTKEY, 0);
            }
        }
        if let Ok(categories) =
            CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
        {
            let _ = categories.UnregisterCategory(&CLSID_RUSTKEY, &GUID_TFCAT_TIP_KEYBOARD, &CLSID_RUSTKEY);
        }
        let class = wide(&class_key());
        let _ = RegDeleteTreeW(HKEY_CLASSES_ROOT, PCWSTR(class.as_ptr()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_is_formatted_with_braces() {
        assert_eq!(braced(&CLSID_RUSTKEY), "{7E2C1F3A-5B0D-4E8A-9C61-3D5A8F2B7E10}");
    }
}
