//! Physical handles and WMI objects are owned by the monitor worker thread.
use crate::{
    ddc_cache::{retry, CapabilityCache, Levels},
    display_config::{self, wide},
    model::{percent, raw_value, Monitor},
    monitor_identity::{instance_key, unique_match},
    wmi::WmiPanel,
};
use std::mem::size_of;
use windows::{
    core::{BOOL, PCWSTR},
    Win32::{
        Devices::Display::*,
        Foundation::{HANDLE, LPARAM, POINT, RECT},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::{GetCursorPos, EDD_GET_DEVICE_INTERFACE_NAME},
    },
};

struct PhysicalHandle(HANDLE);
impl Drop for PhysicalHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyPhysicalMonitor(self.0);
        }
    }
}

enum Control {
    Ddc {
        physical: PhysicalHandle,
        levels: Levels,
    },
    Wmi(WmiPanel),
    Unavailable,
}

pub struct Screen {
    logical: HMONITOR,
    control: Control,
    fresh_levels: Option<Levels>,
    failures: u8,
    pub info: Monitor,
}

fn io_error(context: &str) -> String {
    format!("{context}: {}", std::io::Error::last_os_error())
}

fn read_ddc(handle: HANDLE, high_level: bool) -> Result<Levels, String> {
    let (mut min, mut raw, mut max) = (0, 0, 0);
    let success = unsafe {
        if high_level {
            GetMonitorBrightness(handle, &mut min, &mut raw, &mut max)
        } else {
            GetVCPFeatureAndVCPFeatureReply(handle, 0x10, None, &mut raw, Some(&mut max))
        }
    };
    if success == 0 {
        return Err(io_error("Màn hình chưa phản hồi lệnh đọc độ sáng"));
    }
    Ok(Levels {
        min,
        max,
        value: percent(raw, min, max)?,
        high_level,
    })
}

impl Screen {
    pub fn needs_reconnect(&self) -> bool {
        self.failures >= 2 && !matches!(self.control, Control::Unavailable)
    }
    pub fn remember(&mut self, cache: &mut CapabilityCache) {
        if let Some(levels) = self.fresh_levels.take() {
            cache.remember(&self.info.id, levels);
        }
    }

    pub fn read(&mut self) -> Result<u32, String> {
        let result = match &mut self.control {
            Control::Ddc { physical, levels } => {
                // Prefer the last working API; retry only failures, never successful reads.
                let result =
                    retry(3, || read_ddc(physical.0, levels.high_level)).or_else(|primary| {
                        read_ddc(physical.0, !levels.high_level)
                            .map_err(|fallback| format!("{primary}; dự phòng: {fallback}"))
                    });
                result.map(|read| {
                    *levels = read;
                    self.fresh_levels = Some(read);
                    read.value
                })
            }
            Control::Wmi(panel) => panel.read(),
            Control::Unavailable => Err(self
                .info
                .error
                .clone()
                .unwrap_or("Chưa có backend điều chỉnh cho màn hình này".into())),
        };
        match result {
            Ok(value) => {
                self.failures = 0;
                self.info.brightness = Some(value);
                self.info.supported = true;
                self.info.cached = false;
                self.info.error = None;
                Ok(value)
            }
            Err(error) => {
                self.failures = self.failures.saturating_add(1);
                // One failed read must not erase a previously working capability/range.
                self.info.cached = self.info.brightness.is_some();
                self.info.error = Some(error.clone());
                Err(error)
            }
        }
    }

    pub fn write(&mut self, value: u32) -> Result<(), String> {
        let result = self.write_device(value);
        if let Err(error) = &result {
            self.failures = self.failures.saturating_add(1);
            self.info.cached = self.info.brightness.is_some();
            self.info.error = Some(error.clone());
        }
        result
    }

    fn write_device(&mut self, value: u32) -> Result<(), String> {
        if value > 100 {
            return Err("Độ sáng phải nằm trong 0–100%".into());
        }
        if self.info.brightness == Some(value) && self.info.error.is_none() {
            return Ok(());
        }
        match &mut self.control {
            Control::Ddc { physical, levels } => {
                if levels.max <= levels.min {
                    return Err("Chưa có khoảng độ sáng hợp lệ. Hãy quét lại màn hình.".into());
                }
                let raw = raw_value(value, levels.min, levels.max);
                // A retry is safe for this idempotent absolute write. Bound added latency.
                retry(2, || {
                    let ok = unsafe {
                        if levels.high_level {
                            SetMonitorBrightness(physical.0, raw)
                        } else {
                            SetVCPFeature(physical.0, 0x10, raw)
                        }
                    };
                    if ok != 0 {
                        Ok(())
                    } else {
                        Err(io_error("Không ghi được độ sáng DDC/CI"))
                    }
                })?;
                levels.value = value;
                self.fresh_levels = Some(*levels);
            }
            Control::Wmi(panel) => panel.write(value)?,
            Control::Unavailable => {
                return Err(self
                    .info
                    .error
                    .clone()
                    .unwrap_or("Màn hình chưa sẵn sàng".into()))
            }
        }
        self.info.brightness = Some(value);
        self.info.error = None;
        Ok(())
    }
}

struct LogicalMonitor {
    handle: HMONITOR,
    gdi: String,
    identity: String,
    fallback_name: String,
}

fn logical_monitors() -> Result<Vec<LogicalMonitor>, String> {
    unsafe extern "system" fn collect(
        handle: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let found = &mut *(data.0 as *mut Vec<LogicalMonitor>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(handle, &mut info.monitorInfo).as_bool() {
            return BOOL(1);
        }
        let gdi = wide(&info.szDevice);
        let mut device = DISPLAY_DEVICEW {
            cb: size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        let (identity, name) = if EnumDisplayDevicesW(
            PCWSTR(info.szDevice.as_ptr()),
            0,
            &mut device,
            EDD_GET_DEVICE_INTERFACE_NAME,
        )
        .as_bool()
        {
            (wide(&device.DeviceID), wide(&device.DeviceString))
        } else {
            (String::new(), String::new())
        };
        found.push(LogicalMonitor {
            handle,
            gdi,
            identity,
            fallback_name: name,
        });
        BOOL(1)
    }
    let mut found = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&mut found as *mut _ as isize),
        )
        .ok()
    }
    .map_err(|e| e.to_string())?;
    Ok(found)
}

fn unavailable(
    logical: &LogicalMonitor,
    id: String,
    name: String,
    method: &str,
    error: String,
) -> Screen {
    Screen {
        logical: logical.handle,
        control: Control::Unavailable,
        fresh_levels: None,
        failures: 0,
        info: Monitor {
            id,
            name,
            display: logical.gdi.clone(),
            brightness: None,
            supported: false,
            error: Some(error),
            method: method.into(),
            cached: false,
        },
    }
}

pub fn scan(cache: &CapabilityCache, com_ready: bool) -> Result<Vec<Screen>, String> {
    let targets = display_config::targets().unwrap_or_default();
    let logical = logical_monitors()?;
    let needs_wmi = targets.iter().any(|t| t.internal);
    let (mut panels, wmi_error) = if needs_wmi && com_ready {
        match crate::wmi::panels() {
            Ok(panels) => (panels, None),
            Err(error) => (Vec::new(), Some(error)),
        }
    } else {
        (Vec::new(), None)
    };
    let mut screens = Vec::new();
    for logical in logical {
        let target = targets
            .iter()
            .find(|t| {
                t.gdi == logical.gdi
                    && instance_key(&t.device_path) == instance_key(&logical.identity)
            })
            .or_else(|| targets.iter().find(|t| t.gdi == logical.gdi));
        // Keep legacy interface IDs so existing per-monitor hotkeys still address it.
        let identity = if !logical.identity.is_empty() {
            logical.identity.clone()
        } else {
            target
                .map(|t| t.device_path.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| logical.gdi.clone())
        };
        let name = target
            .map(|t| t.name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| (!logical.fallback_name.is_empty()).then(|| logical.fallback_name.clone()))
            .unwrap_or_else(|| logical.gdi.clone());
        let internal = target.is_some_and(|t| t.internal);
        if internal {
            let keys = [
                instance_key(&identity),
                instance_key(target.map(|t| t.device_path.as_str()).unwrap_or_default()),
            ];
            if let Some(index) = unique_match(&keys, panels.iter().map(|panel| panel.key.as_str()))
            {
                let panel = panels.remove(index);
                let initial = panel.initial;
                screens.push(Screen {
                    logical: logical.handle,
                    control: Control::Wmi(panel),
                    fresh_levels: None,
                    failures: 0,
                    info: Monitor {
                        id: format!("{identity}::0"),
                        name,
                        display: logical.gdi.clone(),
                        brightness: Some(initial),
                        supported: true,
                        error: None,
                        method: "wmi".into(),
                        cached: false,
                    },
                });
                continue;
            }
            let reason = wmi_error.clone().unwrap_or_else(|| {
                if com_ready {
                    "Driver không cung cấp WMI brightness cho đúng màn hình này".into()
                } else {
                    "Không khởi tạo được COM cho backend WMI".into()
                }
            });
            screens.push(unavailable(
                &logical,
                format!("{identity}::0"),
                name,
                "wmi",
                reason,
            ));
            continue;
        }
        let physical = retry(2, || unsafe {
            let mut count = 0;
            GetNumberOfPhysicalMonitorsFromHMONITOR(logical.handle, &mut count)
                .map_err(|e| e.to_string())?;
            if count == 0 || count > 64 {
                return Err("Không có physical monitor hợp lệ".into());
            }
            let mut physical = vec![PHYSICAL_MONITOR::default(); count as usize];
            GetPhysicalMonitorsFromHMONITOR(logical.handle, &mut physical)
                .map_err(|e| e.to_string())?;
            Ok(physical)
        });
        let physical = match physical {
            Ok(physical) => physical,
            Err(error) => {
                screens.push(unavailable(&logical, format!("{identity}::0"), name, "ddc", format!("Chưa kết nối được DDC/CI: {error}. Hãy kiểm tra cáp và bật DDC/CI trong menu màn hình.")));
                continue;
            }
        };
        let count = physical.len();
        for (index, physical) in physical.into_iter().enumerate() {
            let id = format!("{identity}::{index}");
            let known = cache.get(&id);
            let initial = known.unwrap_or(Levels {
                min: 0,
                max: 0,
                value: 0,
                high_level: false,
            });
            // The API success owns the handle. Do not reject its numeric value as a sentinel.
            let mut screen = Screen {
                logical: logical.handle,
                control: Control::Ddc {
                    physical: PhysicalHandle(physical.hPhysicalMonitor),
                    levels: initial,
                },
                fresh_levels: None,
                failures: 0,
                info: Monitor {
                    id,
                    name: if count > 1 {
                        format!("{name} ({})", index + 1)
                    } else {
                        name.clone()
                    },
                    display: logical.gdi.clone(),
                    brightness: known.map(|k| k.value),
                    supported: known.is_some(),
                    error: None,
                    method: "ddc".into(),
                    cached: known.is_some(),
                },
            };
            let _ = screen.read();
            screens.push(screen);
        }
    }
    Ok(screens)
}

pub fn under_cursor(screen: &Screen) -> bool {
    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point).is_ok()
            && MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) == screen.logical
    }
}

pub fn topology() -> Vec<(usize, String, String)> {
    let mut found: Vec<_> = logical_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(|m| (m.handle.0 as usize, m.gdi, m.identity))
        .collect();
    found.sort();
    found
}

#[cfg(test)]
mod live_tests {
    use super::*;
    #[test]
    #[ignore = "Read-only smoke test on the connected Windows hardware"]
    fn attached_monitor_read_and_rescan() {
        let com = crate::wmi::ComApartment::enter();
        let mut cache = CapabilityCache::default();
        let mut first = scan(&cache, com.is_ok()).expect("enumerate attached monitors");
        assert!(
            !first.is_empty(),
            "No display attached; run this test in an interactive Windows session"
        );
        println!(
            "FIRST_SCAN={}",
            serde_json::to_string(&first.iter().map(|s| &s.info).collect::<Vec<_>>()).unwrap()
        );
        let identities: Vec<_> = first.iter().map(|s| s.info.id.clone()).collect();
        for screen in &mut first {
            screen.remember(&mut cache);
        }
        first.clear();
        let second = scan(&cache, com.is_ok()).expect("rescan attached monitors");
        assert_eq!(
            identities,
            second.iter().map(|s| s.info.id.clone()).collect::<Vec<_>>(),
            "IDs changed across rescan without a topology change"
        );
        println!(
            "SECOND_SCAN={}",
            serde_json::to_string(&second.iter().map(|s| &s.info).collect::<Vec<_>>()).unwrap()
        );
        if !second.iter().any(|s| s.info.method == "wmi") {
            println!("WMI_HARDWARE=not present; laptop read/write not verified on this PC");
        }
    }

    #[test]
    #[ignore = "Temporarily changes each external monitor by 1%, then restores it"]
    fn attached_ddc_write_and_restore() {
        let com = crate::wmi::ComApartment::enter();
        let mut screens = scan(&CapabilityCache::default(), com.is_ok()).expect("scan displays");
        let mut tested = 0;
        for screen in screens
            .iter_mut()
            .filter(|s| s.info.supported && s.info.method == "ddc")
        {
            let original = screen.read().expect("read original brightness");
            let requested = if original < 100 {
                original + 1
            } else {
                original - 1
            };
            let written = screen.write(requested);
            std::thread::sleep(std::time::Duration::from_millis(250));
            let actual = screen.read();
            // Always restore before evaluating the test outcome, including a failed write.
            let restored = screen.write(original);
            std::thread::sleep(std::time::Duration::from_millis(250));
            let final_value = screen.read();
            println!(
                "DDC_WRITE_TEST={} original={} requested={} observed={:?} restored={:?}",
                screen.info.name, original, requested, actual, final_value
            );
            restored.expect("restore original brightness");
            assert_eq!(final_value, Ok(original));
            written.expect("write test brightness");
            assert_eq!(
                actual,
                Ok(requested),
                "Monitor did not apply the 1% step exactly"
            );
            tested += 1;
        }
        assert!(tested > 0, "No DDC/CI display attached");
    }
}
