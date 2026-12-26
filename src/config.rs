use std::time::Duration;

pub const CURSOR_SVG: &str = include_str!("assets/cursor.svg");
pub const VIEWBOX_SIZE: f32 = 24.0;
pub const HOTSPOT_X: f32 = 5.0;
pub const HOTSPOT_Y: f32 = 3.5;
pub const TRAY_ICON_SIZE: u32 = 64;
pub const OVERLAY_ICON_SIZE: u32 = 32;
pub const CURSOR_POLL_INTERVAL: Duration = Duration::from_millis(8);
pub const TRAY_TOOLTIP: &str = "CursorFollower";
pub const TOGGLE_CURSOR_MENU_TEXT: &str = "显示/隐藏系统光标";
pub const QUIT_MENU_TEXT: &str = "退出";
