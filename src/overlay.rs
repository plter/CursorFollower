use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BI_RGB,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetCursorPos, HWND_TOPMOST, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::config::{HOTSPOT_X, HOTSPOT_Y, OVERLAY_ICON_SIZE, VIEWBOX_SIZE};
use crate::icon::render_svg;

pub struct CursorOverlay {
    hwnd: HWND,
    mem_dc: HDC,
    dib: HBITMAP,
    hotspot_x: i32,
    hotspot_y: i32,
}

impl CursorOverlay {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let pixmap = render_svg(OVERLAY_ICON_SIZE)?;
        unsafe {
            let mem_dc = CreateCompatibleDC(null_mut());
            if mem_dc.is_null() {
                return Err("failed to create memory device context".into());
            }
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: OVERLAY_ICON_SIZE as i32,
                biHeight: -(OVERLAY_ICON_SIZE as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut bits: *mut c_void = null_mut();
            let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dib.is_null() || bits.is_null() {
                DeleteDC(mem_dc);
                return Err("failed to create layered bitmap".into());
            }
            let src = pixmap.data();
            let dst = std::slice::from_raw_parts_mut(
                bits as *mut u8,
                (OVERLAY_ICON_SIZE * OVERLAY_ICON_SIZE * 4) as usize,
            );
            for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
            SelectObject(mem_dc, dib);

            let class_name: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let title: Vec<u16> = "CursorFollower\0".encode_utf16().collect();
            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_TOPMOST
                | WS_EX_NOACTIVATE;
            let hwnd = CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                OVERLAY_ICON_SIZE as i32,
                OVERLAY_ICON_SIZE as i32,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if hwnd.is_null() {
                DeleteObject(dib);
                DeleteDC(mem_dc);
                return Err("failed to create overlay window".into());
            }

            let icon_scale = OVERLAY_ICON_SIZE as f32 / VIEWBOX_SIZE;
            let hotspot_x = (HOTSPOT_X * icon_scale).round() as i32;
            let hotspot_y = (HOTSPOT_Y * icon_scale).round() as i32;
            let overlay = Self {
                hwnd,
                mem_dc,
                dib,
                hotspot_x,
                hotspot_y,
            };
            overlay.apply_layered_bitmap(0, 0)?;
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(overlay)
        }
    }

    unsafe fn apply_layered_bitmap(&self, x: i32, y: i32) -> Result<(), Box<dyn std::error::Error>> {
        let pt_dst = POINT { x, y };
        let size = SIZE {
            cx: OVERLAY_ICON_SIZE as i32,
            cy: OVERLAY_ICON_SIZE as i32,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let ok = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &pt_dst,
                &size,
                self.mem_dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            )
        };
        if ok == 0 {
            return Err("failed to update layered window".into());
        }
        Ok(())
    }

    pub fn follow_cursor(&self) {
        unsafe {
            let mut cursor = POINT::default();
            if GetCursorPos(&mut cursor) == 0 {
                return;
            }
            let x = cursor.x - self.hotspot_x;
            let y = cursor.y - self.hotspot_y;
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

impl Drop for CursorOverlay {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            DeleteObject(self.dib);
            DeleteDC(self.mem_dc);
        }
    }
}
