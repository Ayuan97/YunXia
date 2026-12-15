use std::sync::atomic::AtomicBool;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub static REGISTERED: AtomicBool = AtomicBool::new(false);

pub fn show(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let _ = app.show();
    if let Some(window) = app.get_webview_window("quick") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = window.emit("quick-focus", ());
        return;
    }
    let result =
        WebviewWindowBuilder::new(app, "quick", WebviewUrl::App("index.html#quick".into()))
            .title("云匣 · 随手记")
            .inner_size(430.0, 320.0)
            .min_inner_size(340.0, 240.0)
            .center()
            .focused(true)
            .always_on_top(true)
            .build();
    if let Err(e) = result {
        let _ = app.emit("status", format!("随手记打开失败 · {e}"));
    }
}

#[cfg(target_os = "macos")]
pub fn register(app: AppHandle) {
    use std::sync::atomic::Ordering;
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

    let result = app.global_shortcut().on_shortcut("Cmd+Alt+N", |app, _, event| {
        if event.state == ShortcutState::Pressed {
            let handle = app.clone();
            tauri::async_runtime::spawn_blocking(move || show(&handle));
        }
    });
    REGISTERED.store(result.is_ok(), Ordering::Release);
}

#[cfg(windows)]
pub fn register(app: AppHandle) {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        },
        WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY},
    };
    std::thread::spawn(move || unsafe {
        // A thread-scoped hotkey works while the main window is hidden in the tray.
        let hwnd = std::ptr::null_mut();
        if RegisterHotKey(hwnd, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, b'N' as u32) == 0 {
            return;
        }
        REGISTERED.store(true, Ordering::Release);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, hwnd, WM_HOTKEY, WM_HOTKEY) > 0 {
            show(&app);
        }
        UnregisterHotKey(hwnd, 1);
        REGISTERED.store(false, Ordering::Release);
    });
}
