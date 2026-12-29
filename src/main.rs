//! tinyasrSub desktop application (iced, Persian, right to left).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ui;

fn main() -> iced::Result {
    ui::run()
}
