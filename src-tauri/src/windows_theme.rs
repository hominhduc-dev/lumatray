use std::io;
use tauri::{tray::TrayIcon, Emitter};
use windows::{
    core::w,
    Win32::{
        Foundation::{LPARAM, WPARAM},
        System::Registry::{
            RegNotifyChangeKeyValue, HKEY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
        },
        UI::WindowsAndMessaging::{
            SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
        },
    },
};
use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_NOTIFY},
    transaction::Transaction,
    RegKey,
};

const THEMES: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes";
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

#[tauri::command]
pub fn system_light() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(PERSONALIZE)
        .and_then(|key| key.get_value::<u32, _>("SystemUsesLightTheme"))
        .unwrap_or(0)
        != 0
}

pub fn watch(app: tauri::AppHandle, tray: TrayIcon, mut light: bool) {
    std::thread::spawn(move || {
        let Ok(themes) =
            RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(THEMES, KEY_NOTIFY)
        else {
            return;
        };
        loop {
            let current = system_light();
            if current != light {
                let _ = tray.set_icon(Some(crate::tray_icon::sun(current)));
                let _ = app.emit_to("osd", "system-light-changed", current);
                light = current;
            }
            // Wait on the registry without polling while the app sits in the tray.
            let result = unsafe {
                RegNotifyChangeKeyValue(
                    HKEY(themes.raw_handle()),
                    true,
                    REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME,
                    None,
                    false,
                )
            };
            if result.is_err() {
                break;
            }
        }
    });
}

fn write_theme(light: bool) -> io::Result<()> {
    let transaction = Transaction::new()?;
    let (key, _) =
        RegKey::predef(HKEY_CURRENT_USER).create_subkey_transacted(PERSONALIZE, &transaction)?;
    let value = u32::from(light);
    key.set_value("AppsUseLightTheme", &value)?;
    key.set_value("SystemUsesLightTheme", &value)?;
    drop(key);
    transaction.commit()
}

#[tauri::command]
pub async fn set_windows_theme(light: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        write_theme(light).map_err(|error| format!("Không lưu được giao diện Windows: {error}"))?;
        // The broadcast can wait on other processes. The UTF-16 literal has static storage.
        let delivered = unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                100,
                None,
            )
        };
        if delivered.0 == 0 {
            return Err(
                "Đã lưu giao diện Windows. Một số cửa sổ có thể cần mở lại để cập nhật.".into(),
            );
        }
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}
