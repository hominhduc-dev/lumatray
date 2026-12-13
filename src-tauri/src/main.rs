#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod brightness;
mod ddc_cache;
mod display;
mod display_config;
mod model;
mod monitor_identity;
mod tray_icon;
mod windows_theme;
mod wmi;
mod worker;

use model::{Action, Binding, Settings};
use std::{collections::HashSet, path::PathBuf, sync::Mutex};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager,
};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use worker::{Job, Worker};

struct ConfigState {
    settings: Mutex<Settings>,
    path: PathBuf,
    startup_notice: String,
}

fn register(app: &tauri::AppHandle, settings: &Settings) -> Result<(), String> {
    for binding in &settings.bindings {
        let binding = binding.clone();
        let shortcut = binding.shortcut.clone();
        app.global_shortcut().on_shortcut(shortcut.as_str(), move |app, _, event| {
            if event.state() == ShortcutState::Pressed {
                let _ = app.state::<Worker>().0.send(Job::Hotkey(binding.clone()));
            }
        }).map_err(|error| format!("Không đăng ký được {shortcut}: {error}. Có thể ứng dụng khác đang sử dụng phím này."))?;
    }
    Ok(())
}

fn validate(settings: &Settings) -> Result<(), String> {
    if settings.bindings.len() > 30 {
        return Err("Tối đa 30 hotkey".into());
    }
    let mut shortcuts = HashSet::new();
    let mut ids = HashSet::new();
    for binding in &settings.bindings {
        let shortcut: Shortcut = binding
            .shortcut
            .parse()
            .map_err(|_| format!("Tổ hợp phím không hợp lệ: {}", binding.shortcut))?;
        if shortcut.mods.is_empty() {
            return Err("Hotkey cần ít nhất một phím Ctrl, Alt, Shift hoặc Win".into());
        }
        if !shortcuts.insert(shortcut.id()) {
            return Err("Hai hành động không được dùng cùng một hotkey".into());
        }
        if binding.id.is_empty() || !ids.insert(&binding.id) {
            return Err("ID hotkey bị trùng hoặc trống".into());
        }
        if binding.target.is_empty() {
            return Err("Chưa chọn màn hình đích".into());
        }
        let min = if matches!(binding.action, Action::Set) {
            0
        } else {
            1
        };
        if binding.amount < min || binding.amount > 100 {
            return Err("Bước điều chỉnh phải là 1–100; preset là 0–100%".into());
        }
    }
    Ok(())
}

fn persist(path: &std::path::Path, settings: &Settings) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    let from: Vec<u16> = temp.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0x1 | 0x8) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

#[tauri::command]
fn get_settings(state: tauri::State<ConfigState>) -> Result<Settings, String> {
    Ok(state.settings.lock().map_err(|e| e.to_string())?.clone())
}

#[tauri::command]
fn startup_notice(state: tauri::State<ConfigState>) -> String {
    state.startup_notice.clone()
}

#[tauri::command]
fn third_party_notices() -> &'static str {
    include_str!("../../THIRD_PARTY_NOTICES.md")
}

#[tauri::command]
fn get_autostart(app: tauri::AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<bool, String> {
    if enabled {
        app.autolaunch().enable()
    } else {
        app.autolaunch().disable()
    }
    .map_err(|e| e.to_string())?;
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

fn background_launch(args: impl IntoIterator<Item = impl AsRef<str>>) -> bool {
    args.into_iter().any(|arg| arg.as_ref() == "--background")
}

#[tauri::command]
fn pause_hotkeys(
    app: tauri::AppHandle,
    state: tauri::State<ConfigState>,
    paused: bool,
) -> Result<(), String> {
    let settings = state.settings.lock().map_err(|e| e.to_string())?;
    app.global_shortcut()
        .unregister_all()
        .map_err(|e| e.to_string())?;
    if !paused {
        if let Err(error) = register(&app, &settings) {
            let _ = app.global_shortcut().unregister_all();
            return Err(error);
        }
    }
    Ok(())
}

#[tauri::command]
fn save_settings(
    app: tauri::AppHandle,
    state: tauri::State<ConfigState>,
    settings: Settings,
) -> Result<(), String> {
    validate(&settings)?;
    let mut current = state.settings.lock().map_err(|e| e.to_string())?;
    app.global_shortcut()
        .unregister_all()
        .map_err(|e| e.to_string())?;
    let result = register(&app, &settings).and_then(|_| persist(&state.path, &settings));
    if let Err(error) = result {
        let _ = app.global_shortcut().unregister_all();
        let restore = register(&app, &current);
        return Err(match restore {
            Ok(()) => error,
            Err(restore) => format!("{error}\nKhôi phục hotkey cũ thất bại: {restore}"),
        });
    }
    *current = settings;
    Ok(())
}

#[tauri::command]
async fn list_monitors(
    worker: tauri::State<'_, Worker>,
    refresh: bool,
) -> Result<Vec<model::Monitor>, String> {
    let worker = worker.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        worker.request(if refresh { Job::Scan } else { Job::List })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn set_brightness(
    worker: tauri::State<'_, Worker>,
    target: String,
    value: u32,
) -> Result<Vec<model::Monitor>, String> {
    if value > 100 {
        return Err("Độ sáng phải nằm trong 0–100%".into());
    }
    let worker = worker.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        worker.request(|reply| Job::Set {
            target,
            value,
            reply,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn osd_visible(app: tauri::AppHandle, visible: bool) {
    if let Some(window) = app.get_webview_window("osd") {
        if visible {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
    }
}

#[tauri::command]
fn preview_osd(app: tauri::AppHandle) -> Result<(), String> {
    app.emit(
        "hotkey-applied",
        serde_json::json!({ "brightness": 65, "label": "Xem thử hiệu ứng" }),
    )
    .map_err(|e| e.to_string())
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !background_launch(args) {
                show_main(app);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                // Keep the existing startup entry across the LumaTray display-name change.
                .app_name("Easy Adjust Brightness")
                .args(["--background"])
                .build(),
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            list_monitors,
            set_brightness,
            get_settings,
            save_settings,
            startup_notice,
            third_party_notices,
            get_autostart,
            set_autostart,
            windows_theme::set_windows_theme,
            windows_theme::system_light,
            pause_hotkeys,
            osd_visible,
            preview_osd
        ])
        .setup(|app| {
            let worker = Worker::start(app.handle().clone());
            app.manage(worker);
            let dir = app.path().app_config_dir()?;
            std::fs::create_dir_all(&dir)?;
            let path = dir.join("settings.json");
            let mut notice = String::new();
            let settings = match std::fs::read(&path) {
                Ok(bytes) => match serde_json::from_slice::<Settings>(&bytes)
                    .map_err(|e| e.to_string())
                    .and_then(|s| {
                        validate(&s)?;
                        Ok(s)
                    }) {
                    Ok(settings) => settings,
                    Err(error) => {
                        notice =
                            format!("Không đọc được cấu hình; file cũ được giữ nguyên: {error}");
                        Settings::default()
                    }
                },
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Settings::default(),
                Err(error) => {
                    notice = format!("Không đọc được cấu hình: {error}");
                    Settings::default()
                }
            };
            if let Err(error) = register(app.handle(), &settings) {
                let _ = app.global_shortcut().unregister_all();
                notice = format!(
                    "{notice}\n{error}\nHotkey chưa được kích hoạt. Mở tab Phím tắt để lưu lại."
                );
            }
            app.manage(ConfigState {
                settings: Mutex::new(settings),
                path,
                startup_notice: notice,
            });
            let open = MenuItem::with_id(app, "open", "Mở LumaTray", true, None::<&str>)?;
            let night = MenuItem::with_id(app, "night", "Ban đêm — 25%", true, None::<&str>)?;
            let work = MenuItem::with_id(app, "work", "Làm việc — 60%", true, None::<&str>)?;
            let maximum = MenuItem::with_id(app, "maximum", "Tối đa — 100%", true, None::<&str>)?;
            let hotkeys =
                MenuItem::with_id(app, "hotkeys", "Thiết lập phím tắt…", true, None::<&str>)?;
            let rescan = MenuItem::with_id(app, "rescan", "Quét lại màn hình", true, None::<&str>)?;
            let preferences = MenuItem::with_id(app, "settings", "Cài đặt…", true, None::<&str>)?;
            let separator = PredefinedMenuItem::separator(app)?;
            let bottom_separator = PredefinedMenuItem::separator(app)?;
            let quit = MenuItem::with_id(app, "quit", "Thoát", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &night,
                    &work,
                    &maximum,
                    &separator,
                    &open,
                    &hotkeys,
                    &rescan,
                    &preferences,
                    &bottom_separator,
                    &quit,
                ],
            )?;
            let system_light = windows_theme::system_light();
            let tray = TrayIconBuilder::new()
                .tooltip("LumaTray")
                .menu(&menu)
                .icon(crate::tray_icon::sun(system_light))
                .show_menu_on_left_click(false);
            let tray = tray
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "hotkeys" => {
                        show_main(app);
                        let _ = app.emit("navigate", "hotkeys");
                    }
                    "settings" => {
                        show_main(app);
                        let _ = app.emit("navigate", "settings");
                    }
                    "rescan" => {
                        let worker = app.state::<Worker>().inner().clone();
                        let app = app.clone();
                        std::thread::spawn(move || {
                            if let Err(error) = worker.request(Job::Scan) {
                                let _ = app.emit("operation-error", error);
                            }
                        });
                    }
                    "night" | "work" | "maximum" => {
                        let amount = match event.id.as_ref() {
                            "night" => 25,
                            "work" => 60,
                            _ => 100,
                        };
                        let binding = Binding {
                            id: format!("tray-{}", event.id.as_ref()),
                            shortcut: String::new(),
                            action: Action::Set,
                            target: "all".into(),
                            amount,
                        };
                        let _ = app.state::<Worker>().0.send(Job::Hotkey(binding));
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            windows_theme::watch(app.handle().clone(), tray, system_light);
            let osd = tauri::WebviewWindowBuilder::new(
                app,
                "osd",
                tauri::WebviewUrl::App("index.html?osd=1".into()),
            )
            .title("Brightness")
            .inner_size(300.0, 80.0)
            .transparent(true)
            .shadow(false)
            .decorations(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(false)
            .focused(false)
            .focusable(false)
            .build()?;
            osd.set_ignore_cursor_events(true)?;
            if let Some(monitor) = osd.primary_monitor()? {
                let width = (300.0 * monitor.scale_factor()) as i32;
                let height = (80.0 * monitor.scale_factor()) as i32;
                let x = monitor.position().x + (monitor.size().width as i32 - width) / 2;
                let y = monitor.position().y + monitor.size().height as i32
                    - height
                    - (85.0 * monitor.scale_factor()) as i32;
                osd.set_position(tauri::PhysicalPosition::new(x, y))?;
            }
            if !background_launch(std::env::args()) {
                show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Không thể khởi động LumaTray");
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::Binding;
    #[test]
    fn startup_argument_keeps_login_launch_hidden() {
        assert!(background_launch([
            "easyadjustbrightness.exe",
            "--background"
        ]));
        assert!(!background_launch(["easyadjustbrightness.exe"]));
        assert!(!background_launch([
            "easyadjustbrightness.exe",
            "--background-other"
        ]));
    }
    fn binding(shortcut: &str, id: &str) -> Binding {
        Binding {
            id: id.into(),
            shortcut: shortcut.into(),
            action: Action::Increase,
            target: "all".into(),
            amount: 5,
        }
    }
    #[test]
    fn reject_duplicate_hotkeys() {
        assert!(validate(&Settings {
            bindings: vec![
                binding("Ctrl+Alt+ArrowUp", "a"),
                binding("Ctrl+Alt+ArrowUp", "b")
            ]
        })
        .is_err());
    }
    #[test]
    fn reject_unmodified_keys_and_zero_step() {
        assert!(validate(&Settings {
            bindings: vec![binding("KeyA", "a")]
        })
        .is_err());
        let mut b = binding("Ctrl+Alt+ArrowUp", "a");
        b.amount = 0;
        assert!(validate(&Settings { bindings: vec![b] }).is_err());
    }
}
