#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod settings;
mod ui;

fn main() -> iced::Result {
    ui::run()
}
