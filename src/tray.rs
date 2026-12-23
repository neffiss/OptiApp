//! The icon next to the clock: opens the window again and starts games.
use crate::App;
use crate::strings::t;
use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
use std::path::PathBuf;

const GAME: &str = "game:";

/// Entries for the games, given with their name and program.
pub fn menu(games: &[(String, PathBuf)]) -> Vec<TrayItem> {
    let mut menu = vec![TrayItem::action("open", t("OptiApp'i aç")), TrayItem::Separator];
    menu.extend(games.iter().map(|(name, exe)| TrayItem::action(format!("{GAME}{}", exe.display()), name)));
    if !games.is_empty() {
        menu.push(TrayItem::Separator);
    }
    menu.push(TrayItem::action("quit", t("Çık")));
    menu
}

/// None where the desktop has no place for such icons.
pub fn start(app: AppHandle<App>) -> Option<Tray> {
    let icon = TrayIcon::from_png_resized(include_bytes!(concat!(env!("OUT_DIR"), "/icon.png")), 32).ok()?;
    let spec = TraySpec::new("io.github.neffiss.OptiApp", "OptiApp", icon).tooltip("OptiApp").menu(menu(&[]));
    let on_event = move |event| match event {
        TrayEvent::Activate { token: Some(token) } => app.activate(token),
        TrayEvent::Activate { .. } => app.open(),
        TrayEvent::Menu(id) => match id.strip_prefix(GAME) {
            Some(exe) => {
                let exe = PathBuf::from(exe);
                app.update(move |s: &mut App, tx| s.play_from_tray(&exe, tx));
            }
            None if id == "open" => app.open(),
            None => app.update(|s: &mut App, tx| s.quit(tx)),
        },
        _ => {}
    };
    Tray::new(spec, on_event).ok()
}
