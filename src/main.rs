#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::sync::Arc;
use std::time::{Duration, Instant};

use resvg::tiny_skia;
use resvg::usvg;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::Foundation::{HWND, POINT};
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
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

const CURSOR_SVG: &str = include_str!("assets/cursor.svg");
const VIEWBOX_SIZE: f32 = 24.0;
const HOTSPOT_X: f32 = 5.0;
const HOTSPOT_Y: f32 = 3.5;
const TRAY_ICON_SIZE: u32 = 64;
const OVERLAY_ICON_SIZE: u32 = 32;
const CURSOR_POLL_INTERVAL: Duration = Duration::from_millis(8);
const TRAY_TOOLTIP: &str = "CursorFollower";
const QUIT_MENU_TEXT: &str = "退出";

enum UserEvent {
    TrayIcon(TrayIconEvent),
    Menu(MenuEvent),
}

struct CursorOverlay {
    hwnd: HWND,
    mem_dc: HDC,
    dib: HBITMAP,
    hotspot_x: i32,
    hotspot_y: i32,
}

impl CursorOverlay {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let tree = usvg::Tree::from_str(
            CURSOR_SVG,
            &usvg::Options::default(),
            &usvg::Resolvers::default(),
        )?;
        let size = tree.size();
        let scale = OVERLAY_ICON_SIZE as f32 / size.width().max(size.height());
        let mut pixmap =
            tiny_skia::Pixmap::new(OVERLAY_ICON_SIZE, OVERLAY_ICON_SIZE).ok_or("failed to allocate pixmap")?;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );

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
            let dib = CreateDIBSection(
                mem_dc,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits,
                null_mut(),
                0,
            );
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
        let size = windows_sys::Win32::Foundation::SIZE {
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

    fn follow_cursor(&self) {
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

fn load_tray_icon() -> Result<Icon, Box<dyn std::error::Error>> {
    let tree = usvg::Tree::from_str(
        CURSOR_SVG,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )?;
    let size = tree.size();
    let mut pixmap = tiny_skia::Pixmap::new(TRAY_ICON_SIZE, TRAY_ICON_SIZE).ok_or("failed to allocate pixmap")?;
    let scale = TRAY_ICON_SIZE as f32 / size.width().max(size.height());
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let mut rgba = pixmap.data().to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = pixel[3] as u32;
        if alpha > 0 && alpha < 255 {
            pixel[0] = ((pixel[0] as u32 * 255) / alpha).min(255) as u8;
            pixel[1] = ((pixel[1] as u32 * 255) / alpha).min(255) as u8;
            pixel[2] = ((pixel[2] as u32 * 255) / alpha).min(255) as u8;
        }
    }
    Ok(Icon::from_rgba(rgba, TRAY_ICON_SIZE, TRAY_ICON_SIZE)?)
}

#[derive(Default)]
struct App {
    tray_icon: Option<TrayIcon>,
    quit_menu_id: Option<MenuId>,
    overlay: Option<CursorOverlay>,
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        if self.tray_icon.is_none() {
            let icon = load_tray_icon().expect("failed to load tray icon");
            let menu = Menu::new();
            let quit_item = MenuItem::new(QUIT_MENU_TEXT, true, None);
            menu.append(&quit_item).expect("failed to append quit item");
            self.quit_menu_id = Some(quit_item.id().clone());
            let tray_icon = TrayIconBuilder::new()
                .with_tooltip(TRAY_TOOLTIP)
                .with_icon(icon)
                .with_menu(Box::new(menu))
                .build()
                .expect("failed to build tray icon");
            self.tray_icon = Some(tray_icon);
        }
        if self.overlay.is_none() {
            let overlay = CursorOverlay::new().expect("failed to create cursor overlay");
            overlay.follow_cursor();
            self.overlay = Some(overlay);
        }
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        _event: WindowEvent,
    ) {
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(overlay) = &self.overlay {
            overlay.follow_cursor();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + CURSOR_POLL_INTERVAL,
        ));
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Menu(event) => {
                if self.quit_menu_id.as_ref() == Some(&event.id) {
                    event_loop.exit();
                }
            }
            UserEvent::TrayIcon(_) => {}
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;

    let proxy = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event| {
        let _ = proxy.send_event(UserEvent::TrayIcon(event));
    }));

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(UserEvent::Menu(event));
    })));

    let mut app = App::default();
    event_loop.run_app(&mut app)?;
    Ok(())
}
