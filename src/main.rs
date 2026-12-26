#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod icon;
mod overlay;
mod system_cursor;
mod tray;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    app::run()
}
