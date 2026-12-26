use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateCursor, DestroyCursor, GetSystemMetrics, OCR_APPSTARTING, OCR_CROSS, OCR_HAND, OCR_HELP,
    OCR_IBEAM, OCR_NO, OCR_NORMAL, OCR_SIZENESW, OCR_SIZENWSE, OCR_SIZENS, OCR_SIZEWE,
    OCR_SIZEALL, OCR_UP, OCR_WAIT, SM_CXCURSOR, SM_CYCURSOR, SPI_SETCURSORS, SPIF_SENDCHANGE,
    SYSTEM_CURSOR_ID, SetSystemCursor, SystemParametersInfoW,
};

const CURSOR_IDS: [SYSTEM_CURSOR_ID; 14] = [
    OCR_NORMAL,
    OCR_IBEAM,
    OCR_WAIT,
    OCR_CROSS,
    OCR_UP,
    OCR_SIZENWSE,
    OCR_SIZENESW,
    OCR_SIZEWE,
    OCR_SIZENS,
    OCR_SIZEALL,
    OCR_NO,
    OCR_HAND,
    OCR_APPSTARTING,
    OCR_HELP,
];

static CONSOLE_HANDLER_REGISTERED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn restore_on_exit(_ctrl_type: u32) -> i32 {
    show();
    0
}

pub fn hide() {
    unsafe {
        if !CONSOLE_HANDLER_REGISTERED.swap(true, Ordering::SeqCst) {
            SetConsoleCtrlHandler(Some(restore_on_exit), 1);
        }
        let width = GetSystemMetrics(SM_CXCURSOR).max(1);
        let height = GetSystemMetrics(SM_CYCURSOR).max(1);
        let stride = (((width as usize) + 15) / 16) * 2;
        let mask_len = (stride * height as usize).max(1);
        let and_plane = vec![0xFFu8; mask_len];
        let xor_plane = vec![0u8; mask_len];
        for cursor_id in CURSOR_IDS {
            let cursor = CreateCursor(
                null_mut(),
                0,
                0,
                width,
                height,
                and_plane.as_ptr() as *const c_void,
                xor_plane.as_ptr() as *const c_void,
            );
            if cursor.is_null() {
                continue;
            }
            if SetSystemCursor(cursor, cursor_id) == 0 {
                DestroyCursor(cursor);
            }
        }
    }
}

pub fn show() {
    unsafe {
        SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), SPIF_SENDCHANGE);
    }
}
