//! Windows 10/11 TSF COM DLL (`jyutime_tsf.dll`) backed by pure-Rust `ime-core`.
//!
//! Compiles on Windows (`cargo build --release -p ime-win`) and cross-type-checks
//! cleanly on macOS via `cargo check --target x86_64-pc-windows-msvc -p ime-win`.

#[cfg(target_os = "windows")]
mod guids;
#[cfg(target_os = "windows")]
mod keys;
#[cfg(target_os = "windows")]
mod langbar;
#[cfg(target_os = "windows")]
mod tsf;
#[cfg(target_os = "windows")]
mod ui;

#[cfg(target_os = "windows")]
mod win_entry {
    use crate::guids::{CLSID_JYUTIME, GUID_PROFILE_CANTONESE, IME_NAME, LANGID_ZH_HK};
    use crate::tsf::JyutTextService;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
    use windows::core::{implement, Interface, Result, GUID, HRESULT, PCWSTR};
    use windows::Win32::Foundation::{
        BOOL, CLASS_E_CLASSNOTAVAILABLE, E_FAIL, E_OUTOFMEMORY, E_POINTER, HINSTANCE, S_FALSE, S_OK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, IClassFactory, IClassFactory_Impl, CLSCTX_INPROC_SERVER,
    };
    use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CLASSES_ROOT,
        KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };
    use windows::Win32::UI::TextServices::{
        CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
        ITfInputProcessorProfileMgr, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
        GUID_TFCAT_TIPCAP_COMLESS,
        GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
        GUID_TFCAT_TIPCAP_SECUREMODE, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
        GUID_TFCAT_TIPCAP_UIELEMENTENABLED, GUID_TFCAT_TIP_KEYBOARD,
    };

    static HINSTANCE_GLOBAL: AtomicIsize = AtomicIsize::new(0);
    static LOCK_COUNT: AtomicI32 = AtomicI32::new(0);

    pub(crate) fn dll_add_ref() {
        LOCK_COUNT.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn dll_release() {
        LOCK_COUNT.fetch_sub(1, Ordering::Relaxed);
    }

    #[implement(IClassFactory)]
    struct ClassFactory;

    impl IClassFactory_Impl for ClassFactory_Impl {
        fn CreateInstance(
            &self,
            _punkouter: Option<&windows::core::IUnknown>,
            riid: *const GUID,
            ppvobject: *mut *mut c_void,
        ) -> Result<()> {
            if ppvobject.is_null() || riid.is_null() {
                return Err(E_POINTER.into());
            }
            let hinst = HINSTANCE(HINSTANCE_GLOBAL.load(Ordering::Relaxed) as *mut c_void);
            let service = JyutTextService::new(hinst);
            let unk: windows::core::IUnknown = service.into();
            let hr = unsafe { unk.query(riid, ppvobject) };
            crate::tsf::trace_log(&format!("ClassFactory::CreateInstance hr=0x{:08X}", hr.0 as u32));
            if hr.is_ok() {
                Ok(())
            } else {
                Err(hr.into())
            }
        }

        fn LockServer(&self, flock: BOOL) -> Result<()> {
            if flock.as_bool() {
                LOCK_COUNT.fetch_add(1, Ordering::Relaxed);
            } else {
                LOCK_COUNT.fetch_sub(1, Ordering::Relaxed);
            }
            Ok(())
        }
    }

    fn guid_str(g: &GUID) -> String {
        format!(
            "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
            g.data1,
            g.data2,
            g.data3,
            g.data4[0],
            g.data4[1],
            g.data4[2],
            g.data4[3],
            g.data4[4],
            g.data4[5],
            g.data4[6],
            g.data4[7],
        )
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn set_reg_sz(subkey: &str, name: Option<&str>, val: &str) -> Result<()> {
        let mut hkey = HKEY::default();
        let sk_w = to_wide(subkey);
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CLASSES_ROOT,
                PCWSTR(sk_w.as_ptr()),
                0,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if status.is_err() {
            return Err(E_FAIL.into());
        }
        let val_w = to_wide(val);
        let bytes = unsafe {
            std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2)
        };
        let name_w = name.map(to_wide);
        let name_ptr = name_w
            .as_ref()
            .map(|v| PCWSTR(v.as_ptr()))
            .unwrap_or(PCWSTR::null());
        let set_ok = unsafe { RegSetValueExW(hkey, name_ptr, 0, REG_SZ, Some(bytes)) };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if set_ok.is_ok() {
            Ok(())
        } else {
            Err(E_FAIL.into())
        }
    }

    #[no_mangle]
    pub extern "system" fn DllMain(
        hinst: HINSTANCE,
        reason: u32,
        _reserved: *mut c_void,
    ) -> BOOL {
        const DLL_PROCESS_ATTACH: u32 = 1;
        if reason == DLL_PROCESS_ATTACH {
            HINSTANCE_GLOBAL.store(hinst.0 as isize, Ordering::Relaxed);
        }
        BOOL(1)
    }

    #[no_mangle]
    pub extern "system" fn DllGetClassObject(
        rclsid: *const GUID,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        if rclsid.is_null() || riid.is_null() || ppv.is_null() {
            return E_POINTER;
        }
        crate::tsf::trace_log("DllGetClassObject called");
        unsafe {
            if *rclsid != CLSID_JYUTIME {
                crate::tsf::trace_log("DllGetClassObject: CLASS_E_CLASSNOTAVAILABLE");
                return CLASS_E_CLASSNOTAVAILABLE;
            }
            let factory: IClassFactory = ClassFactory.into();
            let hr = factory.query(riid, ppv);
            if hr.is_err() {
                crate::tsf::trace_log(&format!("DllGetClassObject: query failed hr=0x{:08X}", hr.0 as u32));
            }
            hr
        }
    }

    #[no_mangle]
    pub extern "system" fn DllCanUnloadNow() -> HRESULT {
        if LOCK_COUNT.load(Ordering::Relaxed) <= 0 {
            S_OK
        } else {
            S_FALSE
        }
    }

    #[no_mangle]
    pub extern "system" fn DllRegisterServer() -> HRESULT {
        let hinst = HINSTANCE(HINSTANCE_GLOBAL.load(Ordering::Relaxed) as *mut c_void);
        let mut buf = [0u16; 512];
        let len = unsafe { GetModuleFileNameW(hinst, &mut buf) } as usize;
        if len == 0 {
            return E_OUTOFMEMORY;
        }
        let dll_path = String::from_utf16_lossy(&buf[..len]);
        let clsid_key = format!("CLSID\\{}", guid_str(&CLSID_JYUTIME));
        let inproc_key = format!("{clsid_key}\\InprocServer32");

        if set_reg_sz(&clsid_key, None, IME_NAME).is_err()
            || set_reg_sz(&inproc_key, None, &dll_path).is_err()
            || set_reg_sz(&inproc_key, Some("ThreadingModel"), "Apartment").is_err()
        {
            return E_FAIL;
        }

        unsafe {
            let mgr: Result<ITfInputProcessorProfileMgr> =
                CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER);
            if let Ok(mgr) = mgr {
                let desc = to_wide(IME_NAME);
                let icon = to_wide(&dll_path);
                let _ = mgr.RegisterProfile(
                    &CLSID_JYUTIME,
                    LANGID_ZH_HK,
                    &GUID_PROFILE_CANTONESE,
                    &desc[..desc.len() - 1],
                    &icon[..icon.len() - 1],
                    0,
                    windows::Win32::UI::Input::KeyboardAndMouse::HKL::default(),
                    0,
                    true,
                    0,
                );
            }
            if let Ok(cat) = CoCreateInstance::<_, ITfCategoryMgr>(
                &CLSID_TF_CategoryMgr,
                None,
                CLSCTX_INPROC_SERVER,
            ) {
                for category in [
                    GUID_TFCAT_TIP_KEYBOARD,
                    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
                    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
                    GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
                    GUID_TFCAT_TIPCAP_COMLESS,
                    GUID_TFCAT_TIPCAP_SECUREMODE,
                    GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
                    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
                ] {
                    let _ = cat.RegisterCategory(&CLSID_JYUTIME, &category, &CLSID_JYUTIME);
                }
            }
        }
        S_OK
    }

    #[no_mangle]
    pub extern "system" fn DllUnregisterServer() -> HRESULT {
        unsafe {
            if let Ok(mgr) = CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
                &CLSID_TF_InputProcessorProfiles,
                None,
                CLSCTX_INPROC_SERVER,
            ) {
                let _ = mgr.UnregisterProfile(&CLSID_JYUTIME, LANGID_ZH_HK, &GUID_PROFILE_CANTONESE, 0);
            }
            if let Ok(cat) = CoCreateInstance::<_, ITfCategoryMgr>(
                &CLSID_TF_CategoryMgr,
                None,
                CLSCTX_INPROC_SERVER,
            ) {
                for category in [
                    GUID_TFCAT_TIP_KEYBOARD,
                    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
                    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
                    GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
                    GUID_TFCAT_TIPCAP_COMLESS,
                    GUID_TFCAT_TIPCAP_SECUREMODE,
                    GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
                    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
                ] {
                    let _ = cat.UnregisterCategory(&CLSID_JYUTIME, &category, &CLSID_JYUTIME);
                }
            }
            let clsid_key = to_wide(&format!("CLSID\\{}", guid_str(&CLSID_JYUTIME)));
            let _ = RegDeleteTreeW(HKEY_CLASSES_ROOT, PCWSTR(clsid_key.as_ptr()));
        }
        S_OK
    }
}
