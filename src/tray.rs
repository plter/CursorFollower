use tray_icon::menu::{Menu, MenuId, MenuItem};
use tray_icon::{TrayIcon, TrayIconBuilder};

use crate::config::{QUIT_MENU_TEXT, TOGGLE_CURSOR_MENU_TEXT, TRAY_TOOLTIP};
use crate::icon::load_tray_icon;

pub struct Tray {
    _icon: TrayIcon,
    toggle_cursor_menu_id: MenuId,
    quit_menu_id: MenuId,
}

impl Tray {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let icon = load_tray_icon()?;
        let menu = Menu::new();
        let toggle_cursor_item = MenuItem::new(TOGGLE_CURSOR_MENU_TEXT, true, None);
        menu.append(&toggle_cursor_item)?;
        let quit_item = MenuItem::new(QUIT_MENU_TEXT, true, None);
        menu.append(&quit_item)?;
        let toggle_cursor_menu_id = toggle_cursor_item.id().clone();
        let quit_menu_id = quit_item.id().clone();
        let tray_icon = TrayIconBuilder::new()
            .with_tooltip(TRAY_TOOLTIP)
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .build()?;
        Ok(Self {
            _icon: tray_icon,
            toggle_cursor_menu_id,
            quit_menu_id,
        })
    }

    pub fn is_toggle_cursor(&self, id: &MenuId) -> bool {
        &self.toggle_cursor_menu_id == id
    }

    pub fn is_quit(&self, id: &MenuId) -> bool {
        &self.quit_menu_id == id
    }
}
