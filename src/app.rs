use std::sync::Arc;
use std::time::Instant;

use tray_icon::menu::MenuEvent;
use tray_icon::TrayIconEvent;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

use crate::config::CURSOR_POLL_INTERVAL;
use crate::overlay::CursorOverlay;
use crate::tray::Tray;

pub enum UserEvent {
    TrayIcon,
    Menu(MenuEvent),
}

#[derive(Default)]
pub struct App {
    tray: Option<Tray>,
    overlay: Option<CursorOverlay>,
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        if self.tray.is_none() {
            self.tray = Some(Tray::new().expect("failed to create tray"));
        }
        if self.overlay.is_none() {
            let mut overlay = CursorOverlay::new().expect("failed to create cursor overlay");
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
        if let Some(overlay) = &mut self.overlay {
            overlay.follow_cursor();
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + CURSOR_POLL_INTERVAL,
        ));
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Menu(event) => {
                let is_quit = self
                    .tray
                    .as_ref()
                    .is_some_and(|tray| tray.is_quit(&event.id));
                if is_quit {
                    event_loop.exit();
                }
            }
            UserEvent::TrayIcon => {}
        }
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    crate::overlay::enable_dpi_awareness();
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;

    let proxy = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |_| {
        let _ = proxy.send_event(UserEvent::TrayIcon);
    }));

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(UserEvent::Menu(event));
    })));

    let mut app = App::default();
    event_loop.run_app(&mut app)?;
    Ok(())
}
