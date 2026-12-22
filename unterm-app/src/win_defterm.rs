//! Windows 11 Default Terminal (`DelegationTerminal`) COM LocalServer32 host.
//!
//! Implements Microsoft's `ITerminalHandoff`, `ITerminalHandoff2`, and
//! `ITerminalHandoff3` COM contracts (`src/host/proxy/ITerminalHandoff.idl` in
//! `microsoft/terminal`) so Windows 11 can hand off console application
//! launches (`cmd.exe`, `pwsh.exe`, `.bat`, CLI tools) directly into Unterm
//! when Unterm is registered under `HKCU\Console\%%Startup\DelegationTerminal`.
//!
//! Architecture:
//! - Registers `CLSID_UNTERM_TERMINAL` (`{9D4E7B62-8C3A-4E15-B4F1-7A2E9C0D5812}`)
//!   via `CoRegisterClassObject` on a dedicated MTA COM thread when Unterm starts.
//! - When Windows invokes `EstablishPtyHandoff`, we take ownership of the ConPTY
//!   pipes (`in`, `out`, `signal`, `reference`, `server`, `client`), bind an
//!   ephemeral `127.0.0.1:0` relay protected by a 256-bit OS CSPRNG token, and
//!   open a new Unterm window/tab running `unterm-cli _defterm-bridge --port <p> --token <t>`.
//! - Zero changes to `unterm-engine` / `next-core`: the handed-off console
//!   process keeps its exact Windows parent, environment, working directory,
//!   and exit code while rendering natively inside Unterm.

/// Stable COM CLSID for Unterm's Windows 11 Default Terminal LocalServer32.
/// Must match `installer/Unterm.wxs` and `unterm-cli/src/default_terminal.rs`.
pub const UNTERM_TERMINAL_CLSID_STR: &str = "{9D4E7B62-8C3A-4E15-B4F1-7A2E9C0D5812}";

#[cfg(not(windows))]
pub fn start_listener() {}

#[cfg(windows)]
pub fn start_listener() {
    imp::start_listener();
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use winapi::shared::guiddef::{IsEqualGUID, GUID, IID, REFIID};
    use winapi::shared::minwindef::{BOOL, DWORD, FALSE, TRUE, ULONG, WORD};
    use winapi::shared::ntdef::{HANDLE, HRESULT, LONG};
    use winapi::shared::winerror::{
        CLASS_E_NOAGGREGATION, E_INVALIDARG, E_NOINTERFACE, E_OUTOFMEMORY, E_POINTER, S_FALSE,
        S_OK,
    };
    use winapi::shared::wtypesbase::CLSCTX_LOCAL_SERVER;
    use winapi::um::combaseapi::{
        CoInitializeEx, CoRegisterClassObject, CoRevokeClassObject, CoUninitialize,
        REGCLS_MULTIPLEUSE,
    };
    use winapi::um::fileapi::{ReadFile, WriteFile};
    use winapi::um::handleapi::{CloseHandle, DuplicateHandle, INVALID_HANDLE_VALUE};
    use winapi::um::namedpipeapi::CreatePipe;
    use winapi::um::objbase::COINIT_MULTITHREADED;
    use winapi::um::processthreadsapi::GetCurrentProcess;
    use winapi::um::synchapi::WaitForSingleObject;
    use winapi::um::unknwnbase::{IUnknown, IUnknownVtbl};
    use winapi::um::winbase::INFINITE;
    use winapi::um::winnt::DUPLICATE_SAME_ACCESS;

    /// `{9D4E7B62-8C3A-4E15-B4F1-7A2E9C0D5812}`
    const CLSID_UNTERM_TERMINAL: GUID = GUID {
        Data1: 0x9D4E_7B62,
        Data2: 0x8C3A,
        Data3: 0x4E15,
        Data4: [0xB4, 0xF1, 0x7A, 0x2E, 0x9C, 0x0D, 0x58, 0x12],
    };

    /// `IUnknown`: `{00000000-0000-0000-C000-000000000046}`
    const IID_IUNKNOWN: IID = GUID {
        Data1: 0x0000_0000,
        Data2: 0x0000,
        Data3: 0x0000,
        Data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    /// `IClassFactory`: `{00000001-0000-0000-C000-000000000046}`
    const IID_ICLASS_FACTORY: IID = GUID {
        Data1: 0x0000_0001,
        Data2: 0x0000,
        Data3: 0x0000,
        Data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    /// `ITerminalHandoff` (v1): `{59D55CCE-FC8A-48B4-ACE8-0A9286C6557F}`
    const IID_ITERMINAL_HANDOFF: IID = GUID {
        Data1: 0x59D5_5CCE,
        Data2: 0xFC8A,
        Data3: 0x48B4,
        Data4: [0xAC, 0xE8, 0x0A, 0x92, 0x86, 0xC6, 0x55, 0x7F],
    };

    /// `ITerminalHandoff2` (v2): `{AA6B364F-4A50-4176-9002-0AE755E7B5EF}`
    const IID_ITERMINAL_HANDOFF2: IID = GUID {
        Data1: 0xAA6B_364F,
        Data2: 0x4A50,
        Data3: 0x4176,
        Data4: [0x90, 0x02, 0x0A, 0xE7, 0x55, 0xE7, 0xB5, 0xEF],
    };

    /// `ITerminalHandoff3` (v3): `{6F23DA90-15C5-4203-9DB0-64E73F1B1B00}`
    const IID_ITERMINAL_HANDOFF3: IID = GUID {
        Data1: 0x6F23_DA90,
        Data2: 0x15C5,
        Data3: 0x4203,
        Data4: [0x9D, 0xB0, 0x64, 0xE7, 0x3F, 0x1B, 0x1B, 0x00],
    };

    /// Matches Microsoft's `TERMINAL_STARTUP_INFO` in `ITerminalHandoff.idl`.
    #[repr(C)]
    #[allow(non_snake_case)]
    struct TerminalStartupInfo {
        pszTitle: *mut u16,
        pszIconPath: *mut u16,
        iconIndex: LONG,
        dwX: DWORD,
        dwY: DWORD,
        dwXSize: DWORD,
        dwYSize: DWORD,
        dwXCountChars: DWORD,
        dwYCountChars: DWORD,
        dwFillAttribute: DWORD,
        dwFlags: DWORD,
        wShowWindow: WORD,
    }

    #[repr(C)]
    struct IClassFactoryVtbl {
        parent: IUnknownVtbl,
        create_instance: unsafe extern "system" fn(
            *mut c_void,
            *mut IUnknown,
            REFIID,
            *mut *mut c_void,
        ) -> HRESULT,
        lock_server: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT,
    }

    #[repr(C)]
    struct ITerminalHandoffVtbl {
        parent: IUnknownVtbl,
        establish: unsafe extern "system" fn(
            *mut c_void,
            HANDLE,
            HANDLE,
            HANDLE,
            HANDLE,
            HANDLE,
            HANDLE,
        ) -> HRESULT,
    }

    #[repr(C)]
    struct ITerminalHandoff2Vtbl {
        parent: IUnknownVtbl,
        establish: unsafe extern "system" fn(
            *mut c_void,
            HANDLE,
            HANDLE,
            HANDLE,
            HANDLE,
            HANDLE,
            HANDLE,
            TerminalStartupInfo,
        ) -> HRESULT,
    }

    #[repr(C)]
    struct ITerminalHandoff3Vtbl {
        parent: IUnknownVtbl,
        establish: unsafe extern "system" fn(
            *mut c_void,
            *mut HANDLE,
            *mut HANDLE,
            HANDLE,
            HANDLE,
            HANDLE,
            HANDLE,
            *const TerminalStartupInfo,
        ) -> HRESULT,
    }

    /// Multi-interface COM object exposing `ITerminalHandoff3`, `ITerminalHandoff2`,
    /// and `ITerminalHandoff` at three consecutive vtable pointers so COM
    /// `QueryInterface` returns the exact requested vtable pointer.
    #[repr(C)]
    struct TerminalHandoffObject {
        vtbl_v3: *const ITerminalHandoff3Vtbl,
        vtbl_v2: *const ITerminalHandoff2Vtbl,
        vtbl_v1: *const ITerminalHandoffVtbl,
        refs: AtomicU32,
    }

    #[repr(C)]
    struct TerminalHandoffFactory {
        vtbl: *const IClassFactoryVtbl,
        refs: AtomicU32,
    }

    static STARTED: AtomicBool = AtomicBool::new(false);

    pub fn start_listener() {
        if STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = std::thread::Builder::new()
            .name("win-defterm-com".into())
            .spawn(|| unsafe {
                let hr = CoInitializeEx(std::ptr::null_mut(), COINIT_MULTITHREADED);
                if hr < 0 {
                    log::debug!("win_defterm: CoInitializeEx failed: 0x{:08x}", hr as u32);
                    return;
                }
                let factory = Box::into_raw(Box::new(TerminalHandoffFactory {
                    vtbl: &FACTORY_VTBL,
                    refs: AtomicU32::new(1),
                }));
                let mut cookie: DWORD = 0;
                let hr = CoRegisterClassObject(
                    &CLSID_UNTERM_TERMINAL,
                    factory as *mut IUnknown,
                    CLSCTX_LOCAL_SERVER,
                    REGCLS_MULTIPLEUSE,
                    &mut cookie,
                );
                if hr < 0 {
                    log::debug!(
                        "win_defterm: CoRegisterClassObject failed: 0x{:08x}",
                        hr as u32
                    );
                    let _ = Box::from_raw(factory);
                    CoUninitialize();
                    return;
                }
                log::info!(
                    "win_defterm: registered Windows 11 Default Terminal COM server {}",
                    super::UNTERM_TERMINAL_CLSID_STR
                );
                // MTA COM server dispatches incoming RPC calls on RPC thread
                // pool threads while this registration stays alive for the
                // lifetime of the process.
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(3600));
                }
                #[allow(unreachable_code)]
                {
                    let _ = CoRevokeClassObject(cookie);
                    CoUninitialize();
                }
            });
    }

    static FACTORY_VTBL: IClassFactoryVtbl = IClassFactoryVtbl {
        parent: IUnknownVtbl {
            QueryInterface: factory_query_interface,
            AddRef: factory_add_ref,
            Release: factory_release,
        },
        create_instance: factory_create_instance,
        lock_server: factory_lock_server,
    };

    static HANDOFF_V3_VTBL: ITerminalHandoff3Vtbl = ITerminalHandoff3Vtbl {
        parent: IUnknownVtbl {
            QueryInterface: handoff_v3_qi,
            AddRef: handoff_v3_add_ref,
            Release: handoff_v3_release,
        },
        establish: handoff_v3_establish,
    };

    static HANDOFF_V2_VTBL: ITerminalHandoff2Vtbl = ITerminalHandoff2Vtbl {
        parent: IUnknownVtbl {
            QueryInterface: handoff_v2_qi,
            AddRef: handoff_v2_add_ref,
            Release: handoff_v2_release,
        },
        establish: handoff_v2_establish,
    };

    static HANDOFF_V1_VTBL: ITerminalHandoffVtbl = ITerminalHandoffVtbl {
        parent: IUnknownVtbl {
            QueryInterface: handoff_v1_qi,
            AddRef: handoff_v1_add_ref,
            Release: handoff_v1_release,
        },
        establish: handoff_v1_establish,
    };

    unsafe extern "system" fn factory_query_interface(
        this: *mut IUnknown,
        riid: REFIID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        if ppv.is_null() {
            return E_POINTER;
        }
        *ppv = std::ptr::null_mut();
        if riid.is_null() {
            return E_INVALIDARG;
        }
        if IsEqualGUID(&*riid, &IID_IUNKNOWN) || IsEqualGUID(&*riid, &IID_ICLASS_FACTORY) {
            *ppv = this as *mut c_void;
            factory_add_ref(this);
            S_OK
        } else {
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn factory_add_ref(this: *mut IUnknown) -> ULONG {
        let obj = &*(this as *const TerminalHandoffFactory);
        obj.refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn factory_release(this: *mut IUnknown) -> ULONG {
        let obj = &*(this as *const TerminalHandoffFactory);
        let prev = obj.refs.fetch_sub(1, Ordering::Release);
        if prev == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(this as *mut TerminalHandoffFactory));
            0
        } else {
            prev - 1
        }
    }

    unsafe extern "system" fn factory_create_instance(
        _this: *mut c_void,
        outer: *mut IUnknown,
        riid: REFIID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        if ppv.is_null() {
            return E_POINTER;
        }
        *ppv = std::ptr::null_mut();
        if !outer.is_null() {
            return CLASS_E_NOAGGREGATION;
        }
        let obj = Box::into_raw(Box::new(TerminalHandoffObject {
            vtbl_v3: &HANDOFF_V3_VTBL,
            vtbl_v2: &HANDOFF_V2_VTBL,
            vtbl_v1: &HANDOFF_V1_VTBL,
            refs: AtomicU32::new(1),
        }));
        let hr = handoff_query_interface_base(obj, riid, ppv);
        handoff_release_base(obj);
        hr
    }

    unsafe extern "system" fn factory_lock_server(_this: *mut c_void, _lock: BOOL) -> HRESULT {
        S_OK
    }

    unsafe fn handoff_query_interface_base(
        obj: *mut TerminalHandoffObject,
        riid: REFIID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        if ppv.is_null() {
            return E_POINTER;
        }
        *ppv = std::ptr::null_mut();
        if riid.is_null() {
            return E_INVALIDARG;
        }
        let iid = &*riid;
        if IsEqualGUID(iid, &IID_IUNKNOWN) || IsEqualGUID(iid, &IID_ITERMINAL_HANDOFF3) {
            *ppv = &mut (*obj).vtbl_v3 as *mut _ as *mut c_void;
        } else if IsEqualGUID(iid, &IID_ITERMINAL_HANDOFF2) {
            *ppv = &mut (*obj).vtbl_v2 as *mut _ as *mut c_void;
        } else if IsEqualGUID(iid, &IID_ITERMINAL_HANDOFF) {
            *ppv = &mut (*obj).vtbl_v1 as *mut _ as *mut c_void;
        } else {
            return E_NOINTERFACE;
        }
        (*obj).refs.fetch_add(1, Ordering::Relaxed);
        S_OK
    }

    unsafe fn handoff_add_ref_base(obj: *mut TerminalHandoffObject) -> ULONG {
        (*obj).refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe fn handoff_release_base(obj: *mut TerminalHandoffObject) -> ULONG {
        let prev = (*obj).refs.fetch_sub(1, Ordering::Release);
        if prev == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(obj));
            0
        } else {
            prev - 1
        }
    }

    unsafe extern "system" fn handoff_v3_qi(
        this: *mut IUnknown,
        riid: REFIID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        handoff_query_interface_base(this as *mut TerminalHandoffObject, riid, ppv)
    }
    unsafe extern "system" fn handoff_v3_add_ref(this: *mut IUnknown) -> ULONG {
        handoff_add_ref_base(this as *mut TerminalHandoffObject)
    }
    unsafe extern "system" fn handoff_v3_release(this: *mut IUnknown) -> ULONG {
        handoff_release_base(this as *mut TerminalHandoffObject)
    }

    unsafe fn base_from_v2(this: *mut c_void) -> *mut TerminalHandoffObject {
        (this as *mut u8).sub(std::mem::size_of::<*const ITerminalHandoff3Vtbl>())
            as *mut TerminalHandoffObject
    }
    unsafe fn base_from_v1(this: *mut c_void) -> *mut TerminalHandoffObject {
        (this as *mut u8).sub(
            std::mem::size_of::<*const ITerminalHandoff3Vtbl>()
                + std::mem::size_of::<*const ITerminalHandoff2Vtbl>(),
        ) as *mut TerminalHandoffObject
    }

    unsafe extern "system" fn handoff_v2_qi(
        this: *mut IUnknown,
        riid: REFIID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        handoff_query_interface_base(base_from_v2(this as *mut c_void), riid, ppv)
    }
    unsafe extern "system" fn handoff_v2_add_ref(this: *mut IUnknown) -> ULONG {
        handoff_add_ref_base(base_from_v2(this as *mut c_void))
    }
    unsafe extern "system" fn handoff_v2_release(this: *mut IUnknown) -> ULONG {
        handoff_release_base(base_from_v2(this as *mut c_void))
    }

    unsafe extern "system" fn handoff_v1_qi(
        this: *mut IUnknown,
        riid: REFIID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        handoff_query_interface_base(base_from_v1(this as *mut c_void), riid, ppv)
    }
    unsafe extern "system" fn handoff_v1_add_ref(this: *mut IUnknown) -> ULONG {
        handoff_add_ref_base(base_from_v1(this as *mut c_void))
    }
    unsafe extern "system" fn handoff_v1_release(this: *mut IUnknown) -> ULONG {
        handoff_release_base(base_from_v1(this as *mut c_void))
    }

    struct OwnedHandle(HANDLE);
    unsafe impl Send for OwnedHandle {}
    impl OwnedHandle {
        fn raw(&self) -> HANDLE {
            self.0
        }
    }
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    unsafe fn dup_handle(h: HANDLE) -> Option<OwnedHandle> {
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            return None;
        }
        let me = GetCurrentProcess();
        let mut out: HANDLE = std::ptr::null_mut();
        if DuplicateHandle(me, h, me, &mut out, 0, FALSE, DUPLICATE_SAME_ACCESS) != 0 {
            Some(OwnedHandle(out))
        } else {
            None
        }
    }

    unsafe extern "system" fn handoff_v3_establish(
        _this: *mut c_void,
        in_out: *mut HANDLE,
        out_out: *mut HANDLE,
        signal: HANDLE,
        reference: HANDLE,
        server: HANDLE,
        client: HANDLE,
        _startup_info: *const TerminalStartupInfo,
    ) -> HRESULT {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if in_out.is_null() || out_out.is_null() {
                return E_POINTER;
            }
            // Create two anonymous pipe pairs:
            //   1. ConPTY reads keyboard input from `conpty_in_read` (returned in `*in_out`);
            //      Unterm writes keyboard input to `term_in_write`.
            //   2. ConPTY writes VT output to `conpty_out_write` (returned in `*out_out`);
            //      Unterm reads VT output from `term_out_read`.
            let mut conpty_in_read: HANDLE = std::ptr::null_mut();
            let mut term_in_write: HANDLE = std::ptr::null_mut();
            if CreatePipe(&mut conpty_in_read, &mut term_in_write, std::ptr::null_mut(), 0) == 0 {
                return E_OUTOFMEMORY;
            }
            let mut term_out_read: HANDLE = std::ptr::null_mut();
            let mut conpty_out_write: HANDLE = std::ptr::null_mut();
            if CreatePipe(&mut term_out_read, &mut conpty_out_write, std::ptr::null_mut(), 0) == 0
            {
                CloseHandle(conpty_in_read);
                CloseHandle(term_in_write);
                return E_OUTOFMEMORY;
            }
            let Some(sig) = dup_handle(signal) else {
                CloseHandle(conpty_in_read);
                CloseHandle(term_in_write);
                CloseHandle(term_out_read);
                CloseHandle(conpty_out_write);
                return E_INVALIDARG;
            };
            let ref_h = dup_handle(reference);
            let srv_h = dup_handle(server);
            let cli_h = dup_handle(client);

            *in_out = conpty_in_read;
            *out_out = conpty_out_write;
            launch_handoff_session(
                OwnedHandle(term_out_read),
                OwnedHandle(term_in_write),
                sig,
                ref_h,
                srv_h,
                cli_h,
            )
        }))
        .unwrap_or(S_FALSE)
    }

    unsafe extern "system" fn handoff_v2_establish(
        this: *mut c_void,
        in_pipe: HANDLE,
        out_pipe: HANDLE,
        signal: HANDLE,
        reference: HANDLE,
        server: HANDLE,
        client: HANDLE,
        _startup_info: TerminalStartupInfo,
    ) -> HRESULT {
        handoff_v1_establish(this, in_pipe, out_pipe, signal, reference, server, client)
    }

    unsafe extern "system" fn handoff_v1_establish(
        _this: *mut c_void,
        in_pipe: HANDLE,
        out_pipe: HANDLE,
        signal: HANDLE,
        reference: HANDLE,
        server: HANDLE,
        client: HANDLE,
    ) -> HRESULT {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (Some(term_out_read), Some(term_in_write), Some(sig)) =
                (dup_handle(in_pipe), dup_handle(out_pipe), dup_handle(signal))
            else {
                return E_INVALIDARG;
            };
            launch_handoff_session(
                term_out_read,
                term_in_write,
                sig,
                dup_handle(reference),
                dup_handle(server),
                dup_handle(client),
            )
        }))
        .unwrap_or(S_FALSE)
    }

    fn random_token() -> String {
        let mut bytes = [0u8; 32];
        let _ = getrandom::fill(&mut bytes);
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let mut diff = 0u8;
        for (x, y) in a.iter().zip(b.iter()) {
            diff |= x ^ y;
        }
        diff == 0
    }

    fn launch_handoff_session(
        term_out_read: OwnedHandle,
        term_in_write: OwnedHandle,
        signal: OwnedHandle,
        reference: Option<OwnedHandle>,
        server: Option<OwnedHandle>,
        client: Option<OwnedHandle>,
    ) -> HRESULT {
        let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
            return E_OUTOFMEMORY;
        };
        let Ok(addr) = listener.local_addr() else {
            return E_OUTOFMEMORY;
        };
        let token = random_token();
        let port = addr.port();

        let cli = unterm_protocol::program_path(unterm_protocol::Program::Cli)
            .to_string_lossy()
            .to_string();
        let command = vec![
            cli,
            "_defterm-bridge".to_string(),
            "--port".to_string(),
            port.to_string(),
            "--token".to_string(),
            token.clone(),
        ];

        // Queue a new window/tab in this process; the GUI event loop picks it
        // up immediately and opens a live Unterm window attached to the relay.
        let _ = unterm_engine::request_window_on(None, None, command);
        crate::tray::request_wake();

        let _ = std::thread::Builder::new()
            .name(format!("win-defterm-relay-{port}"))
            .spawn(move || {
                // Keep ConPTY lifecycle handles alive for the duration of the session.
                let _keep_ref = reference;
                let _keep_srv = server;

                let _ = listener.set_nonblocking(false);
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let Ok(mut writer) = stream.try_clone() else {
                    return;
                };
                let mut reader = BufReader::new(stream);
                let mut auth_line = String::new();
                if reader.read_line(&mut auth_line).is_err()
                    || !constant_time_eq(auth_line.trim().as_bytes(), token.as_bytes())
                {
                    return;
                }

                // Pump ConPTY VT output -> TCP -> bridge stdout.
                let out_pump = std::thread::spawn(move || {
                    let mut buf = [0u8; 16 * 1024];
                    loop {
                        let mut read: DWORD = 0;
                        let ok = unsafe {
                            ReadFile(
                                term_out_read.raw(),
                                buf.as_mut_ptr() as *mut c_void,
                                buf.len() as DWORD,
                                &mut read,
                                std::ptr::null_mut(),
                            )
                        };
                        if ok == 0 || read == 0 {
                            break;
                        }
                        if writer.write_all(&buf[..read as usize]).is_err() {
                            break;
                        }
                        let _ = writer.flush();
                    }
                    let _ = writer.shutdown(std::net::Shutdown::Both);
                });

                // Pump framed bridge input + resize events -> ConPTY in_pipe & signal_pipe.
                let in_pump = std::thread::spawn(move || {
                    let mut hdr = [0u8; 3];
                    while reader.read_exact(&mut hdr).is_ok() {
                        let tag = hdr[0];
                        let len = u16::from_le_bytes([hdr[1], hdr[2]]) as usize;
                        let mut payload = vec![0u8; len];
                        if len > 0 && reader.read_exact(&mut payload).is_err() {
                            break;
                        }
                        match tag {
                            0 => {
                                // Raw keyboard/VT input bytes -> ConPTY input pipe
                                let mut written: DWORD = 0;
                                let ok = unsafe {
                                    WriteFile(
                                        term_in_write.raw(),
                                        payload.as_ptr() as *const c_void,
                                        payload.len() as DWORD,
                                        &mut written,
                                        std::ptr::null_mut(),
                                    )
                                };
                                if ok == 0 {
                                    break;
                                }
                            }
                            1 if payload.len() == 4 => {
                                // Resize -> PTY_SIGNAL_RESIZE_WINDOW (8u16, cols, rows)
                                let mut msg = [0u8; 6];
                                msg[0..2].copy_from_slice(&8u16.to_le_bytes());
                                msg[2..6].copy_from_slice(&payload[0..4]);
                                let mut written: DWORD = 0;
                                unsafe {
                                    WriteFile(
                                        signal.raw(),
                                        msg.as_ptr() as *const c_void,
                                        msg.len() as DWORD,
                                        &mut written,
                                        std::ptr::null_mut(),
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                });

                if let Some(cli_h) = client {
                    unsafe {
                        WaitForSingleObject(cli_h.raw(), INFINITE);
                    }
                }
                let _ = out_pump.join();
                let _ = in_pump.join();
            });

        S_OK
    }
}
