use crate::{
    brightness::adjusted,
    display::{self, Screen},
    model::{Action, Binding, Monitor},
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

type Reply = Sender<Result<Vec<Monitor>, String>>;
pub enum Job {
    List(Reply),
    Scan(Reply),
    Set {
        target: String,
        value: u32,
        reply: Reply,
    },
    Hotkey(Binding),
}
#[derive(Clone)]
pub struct Worker(pub Sender<Job>);

fn snapshot(screens: &[Screen]) -> Vec<Monitor> {
    screens.iter().map(|s| s.info.clone()).collect()
}

// Fold queued changes into one final write per screen. Clamp every step in order.
fn change(
    screens: &mut [Screen],
    bindings: &[Binding],
    dirty: &mut HashSet<usize>,
) -> Result<(), String> {
    let mut desired = HashMap::new();
    let mut errors = Vec::new();
    for binding in bindings {
        let mut matched = false;
        for (index, screen) in screens.iter().enumerate() {
            let selected = match binding.target.as_str() {
                "all" => screen.info.supported,
                "cursor" => display::under_cursor(screen),
                id => crate::monitor_identity::matches_monitor(&screen.info.id, id),
            };
            if !selected {
                continue;
            }
            matched = true;
            if !screen.info.supported || screen.info.brightness.is_none() {
                errors.push(format!(
                    "{} chưa hỗ trợ DDC/CI. Hãy quét lại.",
                    screen.info.name
                ));
                continue;
            }
            let current = desired
                .get(&index)
                .copied()
                .unwrap_or(screen.info.brightness.unwrap_or(0));
            desired.insert(index, adjusted(current, &binding.action, binding.amount));
        }
        if !matched {
            errors.push(
                "Không tìm thấy màn hình đích hỗ trợ DDC/CI. Hãy quét lại hoặc đổi màn hình đích."
                    .into(),
            );
        }
    }
    for (index, screen) in screens.iter_mut().enumerate() {
        let Some(value) = desired.get(&index) else {
            continue;
        };
        match screen.write(*value) {
            Ok(()) => {
                dirty.insert(index);
            }
            Err(error) => {
                screen.info.error = Some(error.clone());
                errors.push(format!("{}: {error}", screen.info.name));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn verify(screens: &mut [Screen], dirty: &mut HashSet<usize>, app: &AppHandle) {
    let mut errors = Vec::new();
    for index in dirty.drain() {
        let Some(screen) = screens.get_mut(index) else {
            continue;
        };
        let expected = screen.info.brightness;
        let result = screen.read().and_then(|actual| {
            if expected.is_some_and(|value| actual.abs_diff(value) > 2) {
                Err(format!("Màn hình báo {actual}% sau khi yêu cầu {}%. HDR hoặc chế độ hình ảnh có thể đang khóa độ sáng.", expected.unwrap_or(0)))
            } else { Ok(actual) }
        });
        if let Err(error) = result {
            screen.info.error = Some(error.clone());
            errors.push(error);
        }
    }
    let _ = app.emit("monitors-changed", snapshot(screens));
    if !errors.is_empty() {
        let _ = app.emit("operation-error", errors.join("\n"));
    }
}

impl Worker {
    pub fn start(app: AppHandle) -> Self {
        let (tx, rx): (Sender<Job>, Receiver<Job>) = mpsc::channel();
        std::thread::spawn(move || {
            // Must outlive every COM interface created by scan().
            let com = crate::wmi::ComApartment::enter();
            let com_ready = com.is_ok();
            let mut cache = crate::ddc_cache::CapabilityCache::default();
            let mut topology = display::topology();
            let mut screens = display::scan(&cache, com_ready).unwrap_or_default();
            for screen in &mut screens {
                screen.remember(&mut cache);
            }
            let mut dirty = HashSet::new();
            let mut last_input = Instant::now();
            let mut last_scan = Instant::now();
            let mut last_refresh = Instant::now();
            let mut deferred = None;
            loop {
                let timeout = if dirty.is_empty() {
                    Duration::from_secs(2)
                } else {
                    Duration::from_millis(250).saturating_sub(last_input.elapsed())
                };
                let job = match deferred
                    .take()
                    .map(Ok)
                    .unwrap_or_else(|| rx.recv_timeout(timeout))
                {
                    Ok(job) => job,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if !dirty.is_empty() {
                            verify(&mut screens, &mut dirty, &app);
                        }
                        let current_topology = display::topology();
                        let retry_unsupported = screens.iter().any(|s| !s.info.supported)
                            && last_scan.elapsed() >= Duration::from_secs(15);
                        let reconnect = screens.iter().any(|s| s.needs_reconnect())
                            && last_scan.elapsed() >= Duration::from_secs(5);
                        if topology != current_topology || retry_unsupported || reconnect {
                            topology = current_topology;
                            for screen in &mut screens {
                                screen.remember(&mut cache);
                            }
                            screens.clear();
                            match display::scan(&cache, com_ready) {
                                Ok(found) => screens = found,
                                Err(error) => {
                                    let _ = app.emit("operation-error", error);
                                }
                            }
                            last_scan = Instant::now();
                            last_refresh = Instant::now();
                            let _ = app.emit("monitors-changed", snapshot(&screens));
                        } else if last_refresh.elapsed() >= Duration::from_secs(30) {
                            for screen in &mut screens {
                                if screen.info.supported {
                                    if let Err(error) = screen.read() {
                                        screen.info.error = Some(error);
                                    }
                                }
                            }
                            last_refresh = Instant::now();
                            let _ = app.emit("monitors-changed", snapshot(&screens));
                        }
                        for screen in &mut screens {
                            screen.remember(&mut cache);
                        }
                        continue;
                    }
                    Err(_) => break,
                };
                match job {
                    Job::List(reply) => {
                        let _ = reply.send(Ok(snapshot(&screens)));
                    }
                    Job::Scan(reply) => {
                        dirty.clear();
                        for screen in &mut screens {
                            screen.remember(&mut cache);
                        }
                        screens.clear();
                        topology = display::topology();
                        let result = display::scan(&cache, com_ready).map(|found| {
                            screens = found;
                            snapshot(&screens)
                        });
                        last_scan = Instant::now();
                        last_refresh = Instant::now();
                        let _ = app.emit("monitors-changed", snapshot(&screens));
                        let _ = reply.send(result);
                    }
                    Job::Set {
                        target,
                        value,
                        reply,
                    } => {
                        let binding = Binding {
                            id: "slider".into(),
                            shortcut: String::new(),
                            action: Action::Set,
                            target,
                            amount: value,
                        };
                        let result = change(&mut screens, &[binding], &mut dirty)
                            .map(|_| snapshot(&screens));
                        last_input = Instant::now();
                        let _ = app.emit("monitors-changed", snapshot(&screens));
                        let _ = reply.send(result);
                    }
                    Job::Hotkey(binding) => {
                        let mut burst = vec![binding];
                        while burst.len() < 64 {
                            match rx.try_recv() {
                                Ok(Job::Hotkey(binding)) => burst.push(binding),
                                Ok(other) => {
                                    deferred = Some(other);
                                    break;
                                }
                                Err(_) => break,
                            }
                        }
                        if let Err(error) = change(&mut screens, &burst, &mut dirty) {
                            let _ = app.emit("operation-error", error);
                        }
                        last_input = Instant::now();
                        let _ = app.emit("monitors-changed", snapshot(&screens));
                        if let Some(binding) = burst.last() {
                            let selected: Vec<_> = screens
                                .iter()
                                .filter(|screen| {
                                    screen.info.supported
                                        && match binding.target.as_str() {
                                            "all" => true,
                                            "cursor" => display::under_cursor(screen),
                                            id => crate::monitor_identity::matches_monitor(
                                                &screen.info.id,
                                                id,
                                            ),
                                        }
                                })
                                .collect();
                            let values: Vec<u32> = selected
                                .iter()
                                .filter_map(|screen| screen.info.brightness)
                                .collect();
                            let brightness = if values.is_empty() {
                                None
                            } else {
                                Some(values.iter().sum::<u32>() / values.len() as u32)
                            };
                            let label = if selected.len() == 1 {
                                selected[0].info.name.clone()
                            } else {
                                format!("{} màn hình", selected.len())
                            };
                            let _ = app.emit(
                                "hotkey-applied",
                                serde_json::json!({"brightness": brightness, "label": label}),
                            );
                        }
                    }
                }
                for screen in &mut screens {
                    screen.remember(&mut cache);
                }
            }
        });
        Self(tx)
    }

    pub fn request(&self, build: impl FnOnce(Reply) -> Job) -> Result<Vec<Monitor>, String> {
        let (tx, rx) = mpsc::channel();
        self.0
            .send(build(tx))
            .map_err(|_| "DDC worker đã dừng".to_string())?;
        rx.recv()
            .map_err(|_| "DDC worker không trả kết quả".to_string())?
    }
}
