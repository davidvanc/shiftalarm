// Geen zwart consolevenster naast de wekker, behalve in een testversie.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(not(target_os = "android"))]
    shiftalarm::run_desktop();
}
