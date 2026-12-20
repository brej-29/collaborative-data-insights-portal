// Never open a console window on Windows: closing it would close the app.
#![windows_subsystem = "windows"]

fn main() {
    ledgerlight_lib::run();
}
