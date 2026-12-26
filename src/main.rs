#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use resvg::tiny_skia;
use resvg::usvg;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

const CURSOR_SVG: &str = include_str!("assets/cursor.svg");
const ICON_SIZE: u32 = 64;
const TRAY_TOOLTIP: &str = "CursorFollower";
const QUIT_MENU_TEXT: &str = "退出";

enum UserEvent {
    TrayIcon(TrayIconEvent),
    Menu(MenuEvent),
}

#[derive(Default)]
struct App {
    tray_icon: Option<TrayIcon>,
    quit_menu_id: Option<MenuId>,
}

fn load_tray_icon() -> Result<Icon, Box<dyn std::error::Error>> {
    let tree = usvg::Tree::from_str(
        CURSOR_SVG,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )?;
    let size = tree.size();
    let mut pixmap = tiny_skia::Pixmap::new(ICON_SIZE, ICON_SIZE).ok_or("failed to allocate pixmap")?;
    let scale = ICON_SIZE as f32 / size.width().max(size.height());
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
    Ok(Icon::from_rgba(rgba, ICON_SIZE, ICON_SIZE)?)
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        if self.tray_icon.is_some() {
            return;
        }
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

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        _event: WindowEvent,
    ) {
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
