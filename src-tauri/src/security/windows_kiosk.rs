//! Windows kiosk keyboard hook (`WH_KEYBOARD_LL`) active strictly while fullscreen is locked.
//! Blocks Alt+Tab, Alt+Esc, Alt+F4, Ctrl+Esc, and Left/Right Windows keys (Win+D, Win+Tab, etc.).
//! Ctrl+Alt+Del (Secure Attention Sequence) remains kernel-enforced as required by Windows.

#[cfg(target_os = "windows")]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::Mutex;
    use std::thread;

    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_F4, VK_LWIN, VK_RWIN, VK_TAB,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
        HHOOK, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT,
        WM_SYSKEYDOWN,
    };

    static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);
    static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
    static HOOK_HANDLE: Mutex<isize> = Mutex::new(0);

    unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && HOOK_ACTIVE.load(Ordering::Relaxed) {
            let msg = wparam as u32;
            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
                let vk = kb.vkCode as u16;
                let alt_down = (kb.flags & LLKHF_ALTDOWN) != 0;
                let ctrl_down = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;

                // Block Win keys (Win+D, Win+Tab, Win+M, Start menu, etc.)
                let is_win_key = vk == VK_LWIN || vk == VK_RWIN;
                // Block Alt+Tab, Alt+Esc, Alt+F4
                let is_alt_switch = alt_down && (vk == VK_TAB || vk == VK_ESCAPE || vk == VK_F4);
                // Block Ctrl+Esc
                let is_ctrl_esc = ctrl_down && vk == VK_ESCAPE;

                if is_win_key || is_alt_switch || is_ctrl_esc {
                    return 1;
                }
            }
        }
        CallNextHookEx(0 as HHOOK, code, wparam, lparam)
    }

    pub fn set_enabled(enabled: bool) {
        if enabled {
            if HOOK_ACTIVE.swap(true, Ordering::SeqCst) {
                return;
            }
            thread::spawn(|| unsafe {
                let tid = GetCurrentThreadId();
                HOOK_THREAD_ID.store(tid, Ordering::SeqCst);

                let hmod = GetModuleHandleW(std::ptr::null());
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0);
                if let Ok(mut guard) = HOOK_HANDLE.lock() {
                    *guard = hook as isize;
                }

                let mut msg: MSG = std::mem::zeroed();
                while HOOK_ACTIVE.load(Ordering::SeqCst)
                    && GetMessageW(&mut msg, 0 as _, 0, 0) > 0
                {
                    if msg.message == WM_QUIT {
                        break;
                    }
                }

                if let Ok(mut guard) = HOOK_HANDLE.lock() {
                    if *guard != 0 {
                        UnhookWindowsHookEx(*guard as HHOOK);
                        *guard = 0;
                    }
                }
                HOOK_THREAD_ID.store(0, Ordering::SeqCst);
            });
        } else {
            HOOK_ACTIVE.store(false, Ordering::SeqCst);
            let tid = HOOK_THREAD_ID.load(Ordering::SeqCst);
            if tid != 0 {
                unsafe {
                    PostThreadMessageW(tid, WM_QUIT, 0, 0);
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    pub fn set_enabled(_enabled: bool) {}
}

pub fn set_windows_kiosk_hook(enabled: bool) {
    imp::set_enabled(enabled);
}
