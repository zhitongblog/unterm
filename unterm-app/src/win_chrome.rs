//! What Windows 11 draws for a window, asked of it rather than imitated.
//!
//! A window that paints its own title bar keeps looking like a port unless
//! the compositor is told what the window is: that it is dark, what colour
//! its edge is when it has focus and when it does not, and where its maximise
//! button is. The last is what the Snap Layouts flyout hangs off -- Windows
//! shows it when the pointer rests on whatever `WM_NCHITTEST` calls
//! `HTMAXBUTTON`, and an app that draws its own buttons has to say where that
//! is. WezTerm does exactly this; Warp does not, and its issue #6638 is the
//! complaint that follows.
//!
//! Everything here is a no-op off Windows, so callers need no `cfg`.

use winit::window::Window;

/// Where a window's maximise button is, in physical client pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl ButtonRect {
    #[cfg_attr(not(windows), allow(dead_code))]
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.left + self.width && y >= self.top && y < self.top + self.height
    }
}

#[cfg(windows)]
mod imp {
    use super::ButtonRect;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use winapi::shared::minwindef::{BOOL, DWORD, LPARAM, LRESULT, UINT, WPARAM};
    use winapi::shared::windef::{HWND, POINT};
    use winapi::um::winuser;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;
    const DWMWA_CLOAK: u32 = 13;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMWCP_ROUND: u32 = 2;
    const DWMSBT_TABBEDWINDOW: u32 = 4;
    const SUBCLASS_ID: usize = 0x756e_7465; // "unte"
    const GCS_RESULTSTR: DWORD = 0x0800;

    #[link(name = "imm32")]
    extern "system" {
        fn ImmGetContext(hwnd: HWND) -> *mut std::ffi::c_void;
        fn ImmReleaseContext(hwnd: HWND, himc: *mut std::ffi::c_void) -> BOOL;
        fn ImmGetCompositionStringW(
            himc: *mut std::ffi::c_void,
            index: DWORD,
            buf: *mut std::ffi::c_void,
            len: DWORD,
        ) -> i32;
    }

    /// Read the committed UTF-16 composition result directly from IMM32 using
    /// a properly aligned `Vec<u16>`.
    unsafe fn read_imm_result_string(hwnd: HWND) -> Option<String> {
        let himc = ImmGetContext(hwnd);
        if himc.is_null() {
            return None;
        }
        let result = (|| {
            let byte_len = ImmGetCompositionStringW(himc, GCS_RESULTSTR, std::ptr::null_mut(), 0);
            if byte_len <= 0 {
                return None;
            }
            let u16_len = (byte_len as usize) / 2;
            let mut buf = vec![0u16; u16_len];
            let got = ImmGetCompositionStringW(
                himc,
                GCS_RESULTSTR,
                buf.as_mut_ptr() as *mut std::ffi::c_void,
                (u16_len * 2) as DWORD,
            );
            if got <= 0 {
                return None;
            }
            buf.truncate((got as usize) / 2);
            String::from_utf16(&buf).ok().filter(|s| !s.is_empty())
        })();
        ImmReleaseContext(hwnd, himc);
        result
    }

    /// Per-window caption + IME fallback state, written by the window procedure
    /// and read by the event loop.
    #[derive(Default)]
    struct Caption {
        maximise: Option<ButtonRect>,
        hovered: bool,
        pressed: bool,
        clicked: bool,
        ime: super::ImeDedupState,
    }

    fn captions() -> &'static Mutex<HashMap<isize, Caption>> {
        static CAPTIONS: std::sync::OnceLock<Mutex<HashMap<isize, Caption>>> =
            std::sync::OnceLock::new();
        CAPTIONS.get_or_init(Default::default)
    }

    pub fn hwnd(window: &Window) -> Option<HWND> {
        let handle = window.window_handle().ok()?;
        match handle.as_raw() {
            RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as HWND),
            _ => None,
        }
    }

    unsafe fn set_u32(hwnd: HWND, attribute: u32, value: u32) -> bool {
        winapi::um::dwmapi::DwmSetWindowAttribute(
            hwnd,
            attribute,
            &value as *const u32 as *const std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        ) >= 0
    }

    pub fn round_corners(window: &Window) {
        if let Some(hwnd) = hwnd(window) {
            // Windows 10 does not know the attribute and says so; square
            // corners there are the platform's own look.
            unsafe { set_u32(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND) };
        }
    }

    pub fn bring_to_front(window: &Window) {
        if let Some(hwnd) = hwnd(window) {
            unsafe {
                if winuser::IsIconic(hwnd) != 0 {
                    winuser::ShowWindow(hwnd, winuser::SW_RESTORE);
                } else if winuser::IsWindowVisible(hwnd) == 0 {
                    winuser::ShowWindow(hwnd, winuser::SW_SHOW);
                }
                let fg_hwnd = winuser::GetForegroundWindow();
                let cur_tid = winapi::um::processthreadsapi::GetCurrentThreadId();
                let fg_tid = winuser::GetWindowThreadProcessId(fg_hwnd, std::ptr::null_mut());
                if cur_tid != fg_tid && fg_tid != 0 {
                    winuser::AttachThreadInput(cur_tid, fg_tid, 1);
                    winuser::SetForegroundWindow(hwnd);
                    winuser::BringWindowToTop(hwnd);
                    winuser::AttachThreadInput(cur_tid, fg_tid, 0);
                } else {
                    winuser::SetForegroundWindow(hwnd);
                    winuser::BringWindowToTop(hwnd);
                }
            }
        }
    }

    pub fn set_startup_cloak(window: &Window, cloaked: bool) {
        if cloaked {
            let _ = window.set_cursor_hittest(false);
        } else {
            let _ = window.set_cursor_hittest(true);
        }
        if let Some(hwnd) = hwnd(window) {
            unsafe {
                let ex_style = winuser::GetWindowLongPtrW(hwnd, winuser::GWL_EXSTYLE);
                let flags = (winuser::WS_EX_LAYERED | winuser::WS_EX_TRANSPARENT) as isize;
                if cloaked {
                    winuser::SetWindowLongPtrW(hwnd, winuser::GWL_EXSTYLE, ex_style | flags);
                    winuser::SetLayeredWindowAttributes(hwnd, 0, 0, winuser::LWA_ALPHA);
                    set_u32(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, 1);
                    set_u32(hwnd, DWMWA_CLOAK, 1);
                } else {
                    winuser::SetLayeredWindowAttributes(hwnd, 0, 255, winuser::LWA_ALPHA);
                    winuser::SetWindowLongPtrW(hwnd, winuser::GWL_EXSTYLE, ex_style & !flags);
                    set_u32(hwnd, DWMWA_CLOAK, 0);
                    set_u32(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, 0);
                    winuser::RedrawWindow(
                        hwnd,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        winuser::RDW_INVALIDATE | winuser::RDW_UPDATENOW | winuser::RDW_FRAME,
                    );
                }
            }
        }
    }

    pub fn set_capture_cloak(window: &Window, cloaked: bool) {
        let _ = window.set_cursor_hittest(!cloaked);
        if let Some(hwnd) = hwnd(window) {
            unsafe {
                let ex_style = winuser::GetWindowLongPtrW(hwnd, winuser::GWL_EXSTYLE);
                let flags = (winuser::WS_EX_LAYERED | winuser::WS_EX_TRANSPARENT) as isize;
                if cloaked {
                    winuser::SetWindowLongPtrW(hwnd, winuser::GWL_EXSTYLE, ex_style | flags);
                    winuser::SetLayeredWindowAttributes(hwnd, 0, 0, winuser::LWA_ALPHA);
                    set_u32(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, 1);
                    set_u32(hwnd, DWMWA_CLOAK, 1);
                } else {
                    winuser::SetLayeredWindowAttributes(hwnd, 0, 255, winuser::LWA_ALPHA);
                    winuser::SetWindowLongPtrW(hwnd, winuser::GWL_EXSTYLE, ex_style & !flags);
                    set_u32(hwnd, DWMWA_CLOAK, 0);
                    set_u32(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, 0);
                    winuser::RedrawWindow(
                        hwnd,
                        std::ptr::null(),
                        std::ptr::null_mut(),
                        winuser::RDW_INVALIDATE | winuser::RDW_UPDATENOW | winuser::RDW_FRAME,
                    );
                }
            }
        }
    }

    pub fn set_dark(window: &Window, dark: bool) {
        if let Some(hwnd) = hwnd(window) {
            unsafe { set_u32(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, dark as BOOL as u32) };
        }
    }

    pub fn set_border(window: &Window, rgb: [f32; 4]) {
        let Some(hwnd) = hwnd(window) else { return };
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        // COLORREF is 0x00BBGGRR.
        let colorref = byte(rgb[0]) | (byte(rgb[1]) << 8) | (byte(rgb[2]) << 16);
        unsafe { set_u32(hwnd, DWMWA_BORDER_COLOR, colorref) };
    }

    pub fn enable_mica_alt(window: &Window) -> bool {
        let Some(hwnd) = hwnd(window) else { return false };
        // The backdrop is drawn behind the frame; extending the frame over
        // the whole client area is what lets it show through the pixels we
        // leave transparent. Before 22H2 the attribute does not exist and
        // the call fails, which is the whole feature test.
        let margins = winapi::um::uxtheme::MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        unsafe {
            if !set_u32(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TABBEDWINDOW) {
                return false;
            }
            winapi::um::dwmapi::DwmExtendFrameIntoClientArea(hwnd, &margins) >= 0
        }
    }

    pub fn install_caption(window: &Window) {
        let Some(hwnd) = hwnd(window) else { return };
        captions()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(hwnd as isize)
            .or_default();
        unsafe {
            winapi::um::commctrl::SetWindowSubclass(hwnd, Some(caption_proc), SUBCLASS_ID, 0);
        }
    }

    pub fn forget(window: &Window) {
        if let Some(hwnd) = hwnd(window) {
            unsafe {
                winapi::um::commctrl::RemoveWindowSubclass(hwnd, Some(caption_proc), SUBCLASS_ID);
            }
            captions()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&(hwnd as isize));
        }
    }

    pub fn set_maximise_button(window: &Window, rect: Option<ButtonRect>) {
        if let Some(hwnd) = hwnd(window) {
            if let Some(caption) = captions()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_mut(&(hwnd as isize))
            {
                caption.maximise = rect;
            }
        }
    }

    pub fn maximise_hovered(window: &Window) -> bool {
        hwnd(window)
            .and_then(|hwnd| {
                captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&(hwnd as isize))
                    .map(|caption| caption.hovered)
            })
            .unwrap_or(false)
    }

    pub fn maximise_pressed(window: &Window) -> bool {
        hwnd(window)
            .and_then(|hwnd| {
                captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&(hwnd as isize))
                    .map(|caption| caption.pressed)
            })
            .unwrap_or(false)
    }

    pub fn take_maximise_click(window: &Window) -> bool {
        hwnd(window)
            .and_then(|hwnd| {
                captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(&(hwnd as isize))
                    .map(|caption| std::mem::take(&mut caption.clicked))
            })
            .unwrap_or(false)
    }

    pub fn take_recovered_ime_commits(window: &Window) -> Vec<String> {
        hwnd(window)
            .and_then(|hwnd| {
                captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(&(hwnd as isize))
                    .map(|caption| caption.ime.take_recovered())
            })
            .unwrap_or_default()
    }

    pub fn should_suppress_winit_ime_commit(window: &Window, text: &str) -> bool {
        hwnd(window)
            .and_then(|hwnd| {
                captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(&(hwnd as isize))
                    .map(|caption| {
                        caption
                            .ime
                            .should_suppress_winit_commit(text, std::time::Instant::now())
                    })
            })
            .unwrap_or(false)
    }

    pub fn work_area(window: &Window) -> Option<(i32, i32, u32, u32)> {
        let hwnd = hwnd(window)?;
        unsafe {
            let monitor = winuser::MonitorFromWindow(hwnd, winuser::MONITOR_DEFAULTTONEAREST);
            if monitor.is_null() {
                return None;
            }
            let mut info: winuser::MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<winuser::MONITORINFO>() as DWORD;
            if winuser::GetMonitorInfoW(monitor, &mut info) == 0 {
                return None;
            }
            let work = info.rcWork;
            let mon = info.rcMonitor;
            let width = (work.right - work.left).max(1) as u32;
            let mut height = (work.bottom - work.top).max(1) as u32;
            if work.left == mon.left
                && work.top == mon.top
                && work.right == mon.right
                && work.bottom == mon.bottom
            {
                height = height.saturating_sub(1).max(1);
            }
            Some((work.left, work.top, width, height))
        }
    }

    /// Ask for a repaint: `WM_PAINT` reaches winit as `RedrawRequested`, so the
    /// hover the procedure just recorded is drawn without waiting for a tick.
    unsafe fn repaint(hwnd: HWND) {
        winuser::RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), winuser::RDW_INTERNALPAINT);
    }

    /// A DirectComposition tree for one window: device, target, one visual.
    ///
    /// A swap chain bound straight to a window is opaque whatever alpha it
    /// is given; one presented through a composition visual keeps its alpha,
    /// which is what lets Mica show through the frame we leave transparent.
    pub struct Composition {
        device: *mut winapi::um::dcomp::IDCompositionDevice,
        target: *mut winapi::um::dcomp::IDCompositionTarget,
        visual: *mut winapi::um::dcomp::IDCompositionVisual,
    }

    impl Composition {
        pub fn new(window: &Window) -> Option<Self> {
            use winapi::Interface;
            let hwnd = hwnd(window)?;
            unsafe {
                let mut device: *mut std::ffi::c_void = std::ptr::null_mut();
                let created = winapi::um::dcomp::DCompositionCreateDevice2(
                    std::ptr::null_mut(),
                    &winapi::um::dcomp::IDCompositionDevice::uuidof(),
                    &mut device,
                );
                if created < 0 || device.is_null() {
                    return None;
                }
                let device = device as *mut winapi::um::dcomp::IDCompositionDevice;
                let mut target = std::ptr::null_mut();
                if (*device).CreateTargetForHwnd(hwnd, 1, &mut target) < 0 || target.is_null() {
                    (*device).Release();
                    return None;
                }
                let mut visual = std::ptr::null_mut();
                if (*device).CreateVisual(&mut visual) < 0 || visual.is_null() {
                    (*target).Release();
                    (*device).Release();
                    return None;
                }
                if (*target).SetRoot(visual as *mut _) < 0 {
                    (*visual).Release();
                    (*target).Release();
                    (*device).Release();
                    return None;
                }
                Some(Composition { device, target, visual })
            }
        }

        /// The visual, as wgpu's `SurfaceTargetUnsafe::CompositionVisual`
        /// takes it.
        pub fn visual(&self) -> *mut std::ffi::c_void {
            self.visual as *mut std::ffi::c_void
        }

        /// Make what was attached to the visual visible. wgpu sets the swap
        /// chain as the visual's content but does not commit the device.
        pub fn commit(&self) -> bool {
            unsafe { (*self.device).Commit() >= 0 }
        }
    }

    impl Drop for Composition {
        fn drop(&mut self) {
            unsafe {
                (*self.visual).Release();
                (*self.target).Release();
                (*self.device).Release();
            }
        }
    }

    unsafe extern "system" fn caption_proc(
        hwnd: HWND,
        message: UINT,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            caption_proc_inner(hwnd, message, wparam, lparam)
        }))
        .unwrap_or_else(|_| winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam))
    }

    unsafe fn caption_proc_inner(
        hwnd: HWND,
        message: UINT,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let key = hwnd as isize;
        match message {
            winuser::WM_NCDESTROY => {
                winapi::um::commctrl::RemoveWindowSubclass(hwnd, Some(caption_proc), SUBCLASS_ID);
                captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&key);
                winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam)
            }
            winuser::WM_GETMINMAXINFO => {
                let result = winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam);
                if lparam != 0 {
                    let monitor =
                        winuser::MonitorFromWindow(hwnd, winuser::MONITOR_DEFAULTTONEAREST);
                    if !monitor.is_null() {
                        let mut info: winuser::MONITORINFO = std::mem::zeroed();
                        info.cbSize = std::mem::size_of::<winuser::MONITORINFO>() as DWORD;
                        if winuser::GetMonitorInfoW(monitor, &mut info) != 0 {
                            let work = info.rcWork;
                            let mon = info.rcMonitor;
                            let width = (work.right - work.left).max(1);
                            let mut height = (work.bottom - work.top).max(1);
                            if work.left == mon.left
                                && work.top == mon.top
                                && work.right == mon.right
                                && work.bottom == mon.bottom
                            {
                                height = (height - 1).max(1);
                            }
                            let mmi = &mut *(lparam as *mut winuser::MINMAXINFO);
                            mmi.ptMaxPosition.x = work.left - mon.left;
                            mmi.ptMaxPosition.y = work.top - mon.top;
                            mmi.ptMaxSize.x = width;
                            mmi.ptMaxSize.y = height;
                            mmi.ptMaxTrackSize.x = mmi.ptMaxTrackSize.x.max(width);
                            mmi.ptMaxTrackSize.y = mmi.ptMaxTrackSize.y.max(height);
                        }
                    }
                }
                result
            }
            winuser::WM_NCHITTEST => {
                let result = winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam);
                if result != winuser::HTCLIENT as LRESULT {
                    return result;
                }
                let mut point = POINT {
                    x: (lparam & 0xFFFF) as i16 as i32,
                    y: ((lparam >> 16) & 0xFFFF) as i16 as i32,
                };
                winuser::ScreenToClient(hwnd, &mut point);
                let over = captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&key)
                    .and_then(|caption| caption.maximise)
                    .is_some_and(|rect| rect.contains(point.x, point.y));
                if over {
                    return winuser::HTMAXBUTTON as LRESULT;
                }
                result
            }
            winuser::WM_NCMOUSEMOVE => {
                let over = wparam == winuser::HTMAXBUTTON as WPARAM;
                let changed = {
                    let mut map = captions().lock().unwrap_or_else(|e| e.into_inner());
                    let caption = map.entry(key).or_default();
                    let changed = caption.hovered != over;
                    caption.hovered = over;
                    if !over {
                        caption.pressed = false;
                    }
                    changed
                };
                if over {
                    let mut track = winuser::TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<winuser::TRACKMOUSEEVENT>() as DWORD,
                        dwFlags: winuser::TME_LEAVE | winuser::TME_NONCLIENT,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    winuser::TrackMouseEvent(&mut track);
                }
                if changed {
                    repaint(hwnd);
                }
                if over {
                    return 0;
                }
                winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam)
            }
            winuser::WM_NCMOUSELEAVE => {
                if let Some(caption) = captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(&key)
                {
                    caption.hovered = false;
                    caption.pressed = false;
                }
                repaint(hwnd);
                winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam)
            }
            // The button is ours: the default procedure would press a classic
            // caption button that is not there, or start a move.
            winuser::WM_NCLBUTTONDOWN | winuser::WM_NCLBUTTONDBLCLK
                if wparam == winuser::HTMAXBUTTON as WPARAM =>
            {
                if let Some(caption) = captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(&key)
                {
                    caption.pressed = true;
                }
                repaint(hwnd);
                0
            }
            winuser::WM_NCLBUTTONUP if wparam == winuser::HTMAXBUTTON as WPARAM => {
                if let Some(caption) = captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(&key)
                {
                    if caption.pressed {
                        caption.clicked = true;
                    }
                    caption.pressed = false;
                }
                repaint(hwnd);
                0
            }
            winuser::WM_IME_STARTCOMPOSITION => {
                let start_result = read_imm_result_string(hwnd);
                if let Some(caption) = captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(&key)
                {
                    caption.ime.on_start_composition(start_result);
                }
                winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam)
            }
            winuser::WM_IME_ENDCOMPOSITION => {
                let end_result = read_imm_result_string(hwnd);
                if let Some(caption) = captions()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get_mut(&key)
                {
                    caption
                        .ime
                        .on_end_composition(end_result, std::time::Instant::now());
                }
                winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam)
            }
            winuser::WM_IME_COMPOSITION => {
                // `winit-0.30` drops `WM_IME_COMPOSITION` whenever its internal
                // `ime_state == ImeState::Disabled` (i.e. when a third-party IME
                // like WeType / Sogou commits a phrase, cloud candidate, or
                // long-sentence chunk without a prior `WM_IME_STARTCOMPOSITION`).
                // We also track active-composition `GCS_RESULTSTR` commits so
                // `WM_IME_ENDCOMPOSITION` and `WM_IME_CHAR` can never replay
                // already-committed text a second time.
                if (lparam as u32 & GCS_RESULTSTR) != 0 {
                    if let Some(text) = read_imm_result_string(hwnd) {
                        let handled_orphan = {
                            let mut guard = captions().lock().unwrap_or_else(|e| e.into_inner());
                            guard.get_mut(&key).map(|caption| {
                                caption
                                    .ime
                                    .on_composition_result(text, std::time::Instant::now())
                            })
                        };
                        if let Some((consumed, needs_repaint)) = handled_orphan {
                            if needs_repaint {
                                repaint(hwnd);
                            }
                            if consumed {
                                return 0;
                            }
                        }
                    }
                }
                winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam)
            }
            winuser::WM_IME_CHAR => {
                // `winit-0.30` does not handle `WM_IME_CHAR`: letting it reach
                // `DefWindowProcW` turns it into an orphan `WM_CHAR` with no
                // preceding `WM_KEYDOWN`, which `winit` explicitly discards.
                let unit = (wparam & 0xFFFF) as u16;
                let needs_repaint = {
                    let mut guard = captions().lock().unwrap_or_else(|e| e.into_inner());
                    guard.get_mut(&key).is_some_and(|caption| {
                        caption.ime.on_ime_char(unit, std::time::Instant::now())
                    })
                };
                if needs_repaint {
                    repaint(hwnd);
                }
                0
            }
            _ => winapi::um::commctrl::DefSubclassProc(hwnd, message, wparam, lparam),
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::ButtonRect;
    use winit::window::Window;
    /// No composition off Windows; the type exists so callers need no `cfg`.
    pub struct Composition;
    impl Composition {
        pub fn new(_: &Window) -> Option<Self> {
            None
        }
        pub fn visual(&self) -> *mut std::ffi::c_void {
            std::ptr::null_mut()
        }
        pub fn commit(&self) -> bool {
            false
        }
    }
    pub fn round_corners(_: &Window) {}
    pub fn bring_to_front(_: &Window) {}
    pub fn set_startup_cloak(_: &Window, _: bool) {}
    pub fn set_capture_cloak(_: &Window, _: bool) {}
    pub fn set_dark(_: &Window, _: bool) {}
    pub fn set_border(_: &Window, _: [f32; 4]) {}
    pub fn enable_mica_alt(_: &Window) -> bool {
        false
    }
    pub fn install_caption(_: &Window) {}
    pub fn forget(_: &Window) {}
    pub fn set_maximise_button(_: &Window, _: Option<ButtonRect>) {}
    pub fn maximise_hovered(_: &Window) -> bool {
        false
    }
    pub fn maximise_pressed(_: &Window) -> bool {
        false
    }
    pub fn take_maximise_click(_: &Window) -> bool {
        false
    }
    pub fn take_recovered_ime_commits(_: &Window) -> Vec<String> {
        Vec::new()
    }
    pub fn should_suppress_winit_ime_commit(_: &Window, _: &str) -> bool {
        false
    }
    pub fn work_area(_: &Window) -> Option<(i32, i32, u32, u32)> {
        None
    }
}

/// Platform-independent state machine for Windows IMM32 commit recovery and
/// stale-replay suppression. Kept outside `#[cfg(windows)]` so every IME edge
/// case is covered by unit tests on all platforms.
#[derive(Default)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct ImeDedupState {
    composing: bool,
    /// Snapshot of `HIMC`'s `GCS_RESULTSTR` when `WM_IME_STARTCOMPOSITION`
    /// began. Windows IMM32 never clears `GCS_RESULTSTR` after a commit; if
    /// `WM_IME_ENDCOMPOSITION` sees the exact same string with no new commit
    /// during this composition (e.g. Esc / Backspace / Shift cancel), `winit`
    /// would erroneously re-commit the previously processed text.
    result_at_start: Option<String>,
    /// Result string committed via `WM_IME_COMPOSITION(GCS_RESULTSTR)` during
    /// the active composition (e.g. a partial commit with `GCS_COMPSTR` still
    /// open).
    committed_in_composition: Option<String>,
    /// One-shot suppression token for a stale `WindowEvent::Ime(Ime::Commit)`
    /// emitted by `winit-0.30`'s `WM_IME_ENDCOMPOSITION` handler.
    suppress_end_commit: Option<(String, std::time::Instant)>,
    /// Last result string present at `WM_IME_ENDCOMPOSITION` or orphan commit,
    /// so trailing `WM_IME_COMPOSITION` messages (Hangul / WeType) are never
    /// recovered a second time.
    last_end_commit: Option<(String, std::time::Instant)>,
    /// Pending characters of a commit already delivered via `WM_IME_COMPOSITION`
    /// (or `WM_IME_ENDCOMPOSITION`), used to suppress duplicate `WM_IME_CHAR`
    /// messages for the same text.
    pending_ime_char_dedup: Option<(String, std::time::Instant)>,
    /// High surrogate waiting for its low surrogate in `WM_IME_CHAR`.
    pending_ime_high_surrogate: Option<u16>,
    /// IME commits recovered from `WM_IME_CHAR` or orphan
    /// `WM_IME_COMPOSITION(GCS_RESULTSTR)` messages dropped by `winit`.
    recovered_ime_commits: Vec<String>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl ImeDedupState {
    const END_SUPPRESS_WINDOW: std::time::Duration = std::time::Duration::from_millis(200);
    const ORPHAN_DEDUP_WINDOW: std::time::Duration = std::time::Duration::from_millis(250);
    const IME_CHAR_DEDUP_WINDOW: std::time::Duration = std::time::Duration::from_millis(150);

    pub(crate) fn on_start_composition(&mut self, current_result: Option<String>) {
        self.composing = true;
        self.result_at_start = current_result;
        self.committed_in_composition = None;
        self.suppress_end_commit = None;
        self.pending_ime_high_surrogate = None;
    }

    /// Handle `WM_IME_COMPOSITION` with `GCS_RESULTSTR`.
    /// Returns `(consumed_by_subclass, needs_repaint)`.
    pub(crate) fn on_composition_result(
        &mut self,
        text: String,
        now: std::time::Instant,
    ) -> (bool, bool) {
        self.suppress_end_commit = None;
        if self.composing {
            // `winit` handles this active-composition commit; record it so
            // neither `WM_IME_ENDCOMPOSITION` nor `WM_IME_CHAR` replays it.
            self.committed_in_composition = Some(text.clone());
            self.pending_ime_char_dedup = Some((text, now));
            return (false, false);
        }
        let duplicate_of_end = self.last_end_commit.as_ref().is_some_and(|(prev, at)| {
            prev == &text && now.saturating_duration_since(*at) < Self::ORPHAN_DEDUP_WINDOW
        });
        let duplicate_of_recent = self
            .pending_ime_char_dedup
            .as_ref()
            .is_some_and(|(prev, at)| {
                prev == &text && now.saturating_duration_since(*at) < Self::IME_CHAR_DEDUP_WINDOW
            });
        if duplicate_of_end || duplicate_of_recent {
            return (true, false);
        }
        self.pending_ime_char_dedup = Some((text.clone(), now));
        self.last_end_commit = Some((text.clone(), now));
        self.recovered_ime_commits.push(text);
        (true, true)
    }

    pub(crate) fn on_end_composition(
        &mut self,
        end_result: Option<String>,
        now: std::time::Instant,
    ) {
        self.composing = false;
        self.pending_ime_high_surrogate = None;
        if let Some(ref text) = end_result {
            let already_committed_here =
                self.committed_in_composition.as_deref() == Some(text.as_str());
            let unchanged_from_start = self.committed_in_composition.is_none()
                && self.result_at_start.as_deref() == Some(text.as_str());
            if already_committed_here || unchanged_from_start {
                // `GCS_RESULTSTR` in HIMC is stale (either already committed
                // earlier in this composition, or left over from a previous
                // processed turn). Suppress the bogus `Ime::Commit` that
                // `winit-0.30` emits when `ime_state == Preedit`.
                self.suppress_end_commit = Some((text.clone(), now));
            } else {
                // Genuine end-only commit (e.g. Korean Hangul): let `winit`
                // emit it and suppress any duplicate trailing `WM_IME_CHAR`.
                self.suppress_end_commit = None;
                self.pending_ime_char_dedup = Some((text.clone(), now));
            }
            self.last_end_commit = Some((text.clone(), now));
        } else {
            self.suppress_end_commit = None;
        }
        self.result_at_start = None;
        self.committed_in_composition = None;
    }

    pub(crate) fn should_suppress_winit_commit(
        &mut self,
        text: &str,
        now: std::time::Instant,
    ) -> bool {
        let Some((ref suppressed, at)) = self.suppress_end_commit else {
            return false;
        };
        if now.saturating_duration_since(at) >= Self::END_SUPPRESS_WINDOW {
            self.suppress_end_commit = None;
            return false;
        }
        if suppressed == text {
            self.suppress_end_commit = None;
            return true;
        }
        false
    }

    /// Handle one UTF-16 code unit from `WM_IME_CHAR`. Returns `true` when
    /// fresh text was recovered and the window should repaint.
    pub(crate) fn on_ime_char(&mut self, unit: u16, now: std::time::Instant) -> bool {
        let decoded = if (0xD800..=0xDBFF).contains(&unit) {
            self.pending_ime_high_surrogate = Some(unit);
            None
        } else if (0xDC00..=0xDFFF).contains(&unit) {
            self.pending_ime_high_surrogate.take().and_then(|hi| {
                std::char::decode_utf16([hi, unit])
                    .next()
                    .and_then(|r| r.ok())
            })
        } else {
            self.pending_ime_high_surrogate = None;
            char::from_u32(unit as u32)
        };
        let Some(ch) = decoded.filter(|c| !c.is_control()) else {
            return false;
        };
        if let Some((ref mut remaining, at)) = self.pending_ime_char_dedup {
            if now.saturating_duration_since(at) >= Self::IME_CHAR_DEDUP_WINDOW {
                self.pending_ime_char_dedup = None;
            } else if remaining.starts_with(ch) {
                remaining.drain(..ch.len_utf8());
                if remaining.is_empty() {
                    self.pending_ime_char_dedup = None;
                }
                return false;
            } else {
                self.pending_ime_char_dedup = None;
            }
        }
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        if let Some(last) = self.recovered_ime_commits.last_mut() {
            last.push_str(s);
        } else {
            self.recovered_ime_commits.push(s.to_string());
        }
        true
    }

    pub(crate) fn take_recovered(&mut self) -> Vec<String> {
        std::mem::take(&mut self.recovered_ime_commits)
    }
}

pub use imp::Composition;

/// Bring the window to foreground and activate it.
pub fn bring_to_front(window: &Window) {
    imp::bring_to_front(window);
}

/// Cloak the window in DWM during startup/creation so `winit`'s internal
/// `ShowWindow(SW_MAXIMIZE)` / `ShowWindow(SW_SHOW)` calls never flash an
/// unrendered black shadow frame before the first GPU frame is presented.
pub fn set_startup_cloak(window: &Window, cloaked: bool) {
    imp::set_startup_cloak(window, cloaked);
}

/// Make the window transparent and click-through while taking a hidden screenshot,
/// without removing its taskbar icon or altering maximized geometry.
pub fn set_capture_cloak(window: &Window, cloaked: bool) {
    imp::set_capture_cloak(window, cloaked);
}

/// Rounded corners, as every other Windows 11 window has.
pub fn round_corners(window: &Window) {
    imp::round_corners(window)
}

/// Tell the compositor the window is dark, so the parts it draws -- the
/// resize border, the shadow's edge, the Alt-Tab thumbnail's frame -- match.
pub fn set_dark(window: &Window, dark: bool) {
    imp::set_dark(window, dark)
}

/// The one-pixel edge Windows 11 draws around a window, in the window's own
/// colours rather than the system's light grey.
pub fn set_border(window: &Window, rgb: [f32; 4]) {
    imp::set_border(window, rgb)
}

/// Put Mica Alt behind the window. False when this Windows has no such
/// backdrop (before 22H2) -- the caller keeps its solid frame.
pub fn enable_mica_alt(window: &Window) -> bool {
    imp::enable_mica_alt(window)
}

/// Start answering hit tests for the maximise button, so Snap Layouts appear.
pub fn install_caption(window: &Window) {
    imp::install_caption(window)
}

/// Drop what is kept about a window that is closing.
pub fn forget(window: &Window) {
    imp::forget(window)
}

/// Where the maximise button is now; `None` when the bar does not show one.
pub fn set_maximise_button(window: &Window, rect: Option<ButtonRect>) {
    imp::set_maximise_button(window, rect)
}

/// The pointer is on the maximise button. Over it, Windows sends the window
/// non-client messages rather than the client ones winit reports, so this is
/// the only way the bar learns about the hover.
pub fn maximise_hovered(window: &Window) -> bool {
    imp::maximise_hovered(window)
}

/// The maximise button is held down.
pub fn maximise_pressed(window: &Window) -> bool {
    imp::maximise_pressed(window)
}

/// A click on the maximise button finished since last asked.
pub fn take_maximise_click(window: &Window) -> bool {
    imp::take_maximise_click(window)
}

/// Drain any Windows IME commits recovered from `WM_IME_CHAR` or orphan
/// `WM_IME_COMPOSITION(GCS_RESULTSTR)` messages that `winit` discards.
pub fn take_recovered_ime_commits(window: &Window) -> Vec<String> {
    imp::take_recovered_ime_commits(window)
}

/// Returns `true` when `winit-0.30` is about to emit a stale `Ime::Commit`
/// read from Windows IMM32's uncleared `GCS_RESULTSTR` buffer during
/// `WM_IME_ENDCOMPOSITION` (e.g. after cancelling composition or after a
/// partial commit).
pub fn should_suppress_winit_ime_commit(window: &Window, text: &str) -> bool {
    imp::should_suppress_winit_ime_commit(window, text)
}

/// The work area (excluding taskbar) of the monitor currently containing `window`.
pub fn work_area(window: &Window) -> Option<(i32, i32, u32, u32)> {
    imp::work_area(window)
}

#[cfg(test)]
mod caption_tests {
    use super::{ButtonRect, ImeDedupState};
    use std::time::{Duration, Instant};

    #[test]
    fn a_button_contains_its_own_pixels_and_no_others() {
        let rect = ButtonRect { left: 100, top: 0, width: 46, height: 32 };
        assert!(rect.contains(100, 0));
        assert!(rect.contains(145, 31));
        assert!(!rect.contains(146, 10), "the right edge belongs to the next button");
        assert!(!rect.contains(120, 32), "below the bar is the terminal");
        assert!(!rect.contains(99, 10));
    }

    #[test]
    fn cancelled_composition_suppresses_stale_gcs_resultstr_replay() {
        let mut ime = ImeDedupState::default();
        let t0 = Instant::now();
        // Turn 1: user committed "已经处理过的内容".
        ime.on_start_composition(None);
        assert_eq!(ime.on_composition_result("已经处理过的内容".into(), t0), (false, false));
        assert!(!ime.should_suppress_winit_commit("已经处理过的内容", t0));
        ime.on_end_composition(Some("已经处理过的内容".into()), t0);

        // Turn 2 (later): HIMC still holds "已经处理过的内容" in GCS_RESULTSTR.
        // User types pinyin then hits Backspace/Esc/Shift to cancel.
        let t1 = t0 + Duration::from_secs(5);
        ime.on_start_composition(Some("已经处理过的内容".into()));
        ime.on_end_composition(Some("已经处理过的内容".into()), t1);

        // winit's WM_IME_ENDCOMPOSITION tries to re-commit the stale string -> suppressed!
        assert!(ime.should_suppress_winit_commit("已经处理过的内容", t1));
        // One-shot consumption: does not stay armed.
        assert!(!ime.should_suppress_winit_commit("已经处理过的内容", t1));
    }

    #[test]
    fn partial_commit_followed_by_end_composition_does_not_double_commit() {
        let mut ime = ImeDedupState::default();
        let t0 = Instant::now();
        ime.on_start_composition(None);
        // WeType long sentence partial commit (GCS_RESULTSTR | GCS_COMPSTR):
        // winit commits "今天天气" and sets ime_state = Preedit.
        assert_eq!(ime.on_composition_result("今天天气".into(), t0), (false, false));
        assert!(!ime.should_suppress_winit_commit("今天天气", t0));
        // User cancels remaining pinyin -> WM_IME_ENDCOMPOSITION sees same GCS_RESULTSTR.
        let t1 = t0 + Duration::from_millis(50);
        ime.on_end_composition(Some("今天天气".into()), t1);
        assert!(ime.should_suppress_winit_commit("今天天气", t1));
    }

    #[test]
    fn intentionally_typing_the_same_chinese_phrase_twice_still_commits_both() {
        let mut ime = ImeDedupState::default();
        let t0 = Instant::now();
        ime.on_start_composition(None);
        assert_eq!(ime.on_composition_result("好的".into(), t0), (false, false));
        assert!(!ime.should_suppress_winit_commit("好的", t0));
        ime.on_end_composition(Some("好的".into()), t0);

        // User immediately types "好的" a second time and commits it.
        let t1 = t0 + Duration::from_millis(40);
        ime.on_start_composition(Some("好的".into()));
        assert_eq!(ime.on_composition_result("好的".into(), t1), (false, false));
        assert!(!ime.should_suppress_winit_commit("好的", t1));
        ime.on_end_composition(Some("好的".into()), t1);
    }

    #[test]
    fn trailing_wm_ime_char_after_composition_commit_is_deduplicated() {
        let mut ime = ImeDedupState::default();
        let t0 = Instant::now();
        ime.on_start_composition(None);
        assert_eq!(ime.on_composition_result("你好".into(), t0), (false, false));
        for u in "你好".encode_utf16() {
            assert!(!ime.on_ime_char(u, t0 + Duration::from_millis(5)));
        }
        assert!(ime.take_recovered().is_empty());

        // Standalone WM_IME_CHAR without a prior composition commit still recovers.
        for u in "世界".encode_utf16() {
            assert!(ime.on_ime_char(u, t0 + Duration::from_millis(10)));
        }
        assert_eq!(ime.take_recovered(), vec!["世界".to_string()]);
    }

    #[test]
    fn genuine_hangul_end_only_commit_is_preserved_and_trailing_composition_deduped() {
        let mut ime = ImeDedupState::default();
        let t0 = Instant::now();
        ime.on_start_composition(Some("가".into()));
        // Hangul commits a brand-new character only at WM_IME_ENDCOMPOSITION.
        ime.on_end_composition(Some("나".into()), t0);
        assert!(!ime.should_suppress_winit_commit("나", t0));
        // Trailing WM_IME_COMPOSITION(GCS_RESULTSTR) for "나" is deduplicated.
        assert_eq!(
            ime.on_composition_result("나".into(), t0 + Duration::from_millis(10)),
            (true, false)
        );
        assert!(ime.take_recovered().is_empty());
    }

    #[test]
    fn orphan_wetype_cloud_commit_recovers_once_and_dedups_ime_char() {
        let mut ime = ImeDedupState::default();
        let t0 = Instant::now();
        assert_eq!(
            ime.on_composition_result("云端候选词".into(), t0),
            (true, true)
        );
        for u in "云端候选词".encode_utf16() {
            assert!(!ime.on_ime_char(u, t0 + Duration::from_millis(5)));
        }
        assert_eq!(ime.take_recovered(), vec!["云端候选词".to_string()]);
    }
}
