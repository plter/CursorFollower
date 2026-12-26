use windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor;

pub fn hide() {
    unsafe {
        while ShowCursor(0) >= 0 {}
    }
}

pub fn show() {
    unsafe {
        while ShowCursor(1) < 0 {}
    }
}
