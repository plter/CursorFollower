use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use resvg::tiny_skia;
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BI_RGB,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, SelectObject,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetCursorPos, HWND_TOPMOST, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, ULW_ALPHA,
    UpdateLayeredWindow, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::config::{CURSOR_POLL_INTERVAL, HOTSPOT_X, HOTSPOT_Y, OVERLAY_ICON_SIZE, VIEWBOX_SIZE};
use crate::icon::render_svg;

const DEFAULT_DPI: u32 = 96;

pub fn enable_dpi_awareness() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub struct CursorOverlayHandle {
    visible: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl CursorOverlayHandle {
    pub fn start(visible: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let visible = Arc::new(AtomicBool::new(visible));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_visible = Arc::clone(&visible);
        let thread_stop = Arc::clone(&stop);
        let (init_tx, init_rx) = mpsc::channel::<Result<(), String>>();
        let thread = std::thread::Builder::new()
            .name("cursor-overlay".into())
            .spawn(move || overlay_thread(thread_visible, thread_stop, init_tx))?;
        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                visible,
                stop,
                thread: Some(thread),
            }),
            Ok(Err(err)) => {
                let _ = thread.join();
                Err(err.into())
            }
            Err(_) => {
                let _ = thread.join();
                Err("failed to initialize cursor overlay thread".into())
            }
        }
    }

    pub fn set_visible(&self, visible: bool) {
        self.visible.store(visible, Ordering::Relaxed);
    }
}

impl Drop for CursorOverlayHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn overlay_thread(
    visible: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    init_tx: mpsc::Sender<Result<(), String>>,
) {
    let mut overlay = match CursorOverlay::new() {
        Ok(overlay) => {
            let _ = init_tx.send(Ok(()));
            overlay
        }
        Err(err) => {
            let _ = init_tx.send(Err(err.to_string()));
            return;
        }
    };
    while !stop.load(Ordering::Acquire) {
        let should_show = visible.load(Ordering::Relaxed);
        overlay.set_visible(should_show);
        if should_show {
            overlay.follow_cursor();
        }
        std::thread::sleep(CURSOR_POLL_INTERVAL);
    }
}

struct CursorOverlay {
    hwnd: HWND,
    mem_dc: HDC,
    dib: HBITMAP,
    default_bitmap: HGDIOBJ,
    monitor: HMONITOR,
    pixel_size: u32,
    hotspot_x: i32,
    hotspot_y: i32,
    visible: bool,
}

impl CursorOverlay {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut cursor = POINT::default();
        unsafe {
            GetCursorPos(&mut cursor);
        }
        let monitor = unsafe { MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST) };
        let dpi = if monitor.is_null() {
            DEFAULT_DPI
        } else {
            dpi_for_monitor(monitor)
        };
        let pixel_size = scaled_icon_size(dpi);
        let pixmap = render_svg(pixel_size)?;

        unsafe {
            let mem_dc = CreateCompatibleDC(null_mut());
            if mem_dc.is_null() {
                return Err("failed to create memory device context".into());
            }
            let dib = match create_layered_bitmap(mem_dc, &pixmap, pixel_size) {
                Ok(dib) => dib,
                Err(err) => {
                    DeleteDC(mem_dc);
                    return Err(err);
                }
            };
            let default_bitmap = SelectObject(mem_dc, dib);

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
                pixel_size as i32,
                pixel_size as i32,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if hwnd.is_null() {
                SelectObject(mem_dc, default_bitmap);
                DeleteObject(dib);
                DeleteDC(mem_dc);
                return Err("failed to create overlay window".into());
            }

            let icon_scale = pixel_size as f32 / VIEWBOX_SIZE;
            let overlay = Self {
                hwnd,
                mem_dc,
                dib,
                default_bitmap,
                monitor,
                pixel_size,
                hotspot_x: (HOTSPOT_X * icon_scale).round() as i32,
                hotspot_y: (HOTSPOT_Y * icon_scale).round() as i32,
                visible: true,
            };
            overlay.apply_layered_bitmap(0, 0)?;
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(overlay)
        }
    }

    fn update_bitmap(&mut self, pixel_size: u32) -> Result<(), Box<dyn std::error::Error>> {
        let pixmap = render_svg(pixel_size)?;
        unsafe {
            let dib = create_layered_bitmap(self.mem_dc, &pixmap, pixel_size)?;
            let old = SelectObject(self.mem_dc, dib);
            if !old.is_null() && old != self.default_bitmap {
                DeleteObject(old);
            }
            self.dib = dib;
        }
        self.pixel_size = pixel_size;
        let icon_scale = pixel_size as f32 / VIEWBOX_SIZE;
        self.hotspot_x = (HOTSPOT_X * icon_scale).round() as i32;
        self.hotspot_y = (HOTSPOT_Y * icon_scale).round() as i32;
        Ok(())
    }

    unsafe fn apply_layered_bitmap(&self, x: i32, y: i32) -> Result<(), Box<dyn std::error::Error>> {
        let pt_dst = POINT { x, y };
        let size = SIZE {
            cx: self.pixel_size as i32,
            cy: self.pixel_size as i32,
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

    fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        unsafe {
            ShowWindow(
                self.hwnd,
                if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
        if visible {
            self.follow_cursor();
        }
    }

    fn follow_cursor(&mut self) {
        if !self.visible {
            return;
        }
        unsafe {
            let mut cursor = POINT::default();
            if GetCursorPos(&mut cursor) == 0 {
                return;
            }
            let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
            if monitor != self.monitor {
                self.monitor = monitor;
                let dpi = if monitor.is_null() {
                    DEFAULT_DPI
                } else {
                    dpi_for_monitor(monitor)
                };
                let pixel_size = scaled_icon_size(dpi);
                if pixel_size != self.pixel_size {
                    if self.update_bitmap(pixel_size).is_err() {
                        return;
                    }
                    let x = cursor.x - self.hotspot_x;
                    let y = cursor.y - self.hotspot_y;
                    if self.apply_layered_bitmap(x, y).is_err() {
                        return;
                    }
                    SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        x,
                        y,
                        self.pixel_size as i32,
                        self.pixel_size as i32,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    return;
                }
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
            SelectObject(self.mem_dc, self.default_bitmap);
            DeleteObject(self.dib);
            DeleteDC(self.mem_dc);
        }
    }
}

fn dpi_for_monitor(monitor: HMONITOR) -> u32 {
    let mut dpi_x = 0u32;
    let mut dpi_y = 0u32;
    let result = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    if result == 0 && dpi_x > 0 {
        dpi_x
    } else {
        DEFAULT_DPI
    }
}

fn scaled_icon_size(dpi: u32) -> u32 {
    let size = (OVERLAY_ICON_SIZE as f64 * dpi as f64 / DEFAULT_DPI as f64).round() as u32;
    size.max(1)
}

fn create_layered_bitmap(
    mem_dc: HDC,
    pixmap: &tiny_skia::Pixmap,
    size: u32,
) -> Result<HBITMAP, Box<dyn std::error::Error>> {
    unsafe {
        let mut bmi: BITMAPINFO = zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        };
        let mut bits: *mut c_void = null_mut();
        let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if dib.is_null() || bits.is_null() {
            if !dib.is_null() {
                DeleteObject(dib);
            }
            return Err("failed to create layered bitmap".into());
        }
        let src = pixmap.data();
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
        for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = s[3];
        }
        Ok(dib)
    }
}
