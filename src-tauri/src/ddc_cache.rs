use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levels {
    pub min: u32,
    pub max: u32,
    pub value: u32,
    pub high_level: bool,
}

#[derive(Default)]
pub struct CapabilityCache {
    entries: HashMap<String, (Levels, Instant)>,
}
impl CapabilityCache {
    pub fn get(&self, id: &str) -> Option<Levels> {
        self.entries
            .get(id)
            .filter(|(_, time)| time.elapsed() < Duration::from_secs(1800))
            .map(|(levels, _)| *levels)
    }
    pub fn remember(&mut self, id: &str, levels: Levels) {
        if levels.max <= levels.min {
            return;
        }
        self.entries
            .retain(|_, (_, time)| time.elapsed() < Duration::from_secs(1800));
        if self.entries.len() >= 256 && !self.entries.contains_key(id) {
            if let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, time))| *time)
                .map(|(id, _)| id.clone())
            {
                self.entries.remove(&oldest);
            }
        }
        self.entries.insert(id.to_owned(), (levels, Instant::now()));
    }
}

pub fn retry<T>(
    attempts: usize,
    mut operation: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    retry_with(attempts, &mut operation, |attempt| {
        std::thread::sleep(Duration::from_millis(25 * attempt as u64))
    })
}

fn retry_with<T>(
    attempts: usize,
    mut operation: impl FnMut() -> Result<T, String>,
    mut delay: impl FnMut(usize),
) -> Result<T, String> {
    let mut error = "Không có lần thử giao tiếp màn hình".to_owned();
    for attempt in 0..attempts {
        if attempt > 0 {
            delay(attempt);
        }
        match operation() {
            Ok(value) => return Ok(value),
            Err(failure) => error = failure,
        }
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn success_does_not_sleep_and_failures_are_bounded() {
        let (mut calls, mut waits) = (0, 0);
        let result = retry_with(
            3,
            || {
                calls += 1;
                if calls < 3 {
                    Err("busy".into())
                } else {
                    Ok(42)
                }
            },
            |_| waits += 1,
        );
        assert_eq!(result, Ok(42));
        assert_eq!((calls, waits), (3, 2));
        assert_eq!(
            retry_with(2, || Ok(1), |_| panic!("No delay on success")),
            Ok(1)
        );
        let mut attempts = 0;
        let result: Result<(), String> = retry_with(
            2,
            || {
                attempts += 1;
                Err("offline".into())
            },
            |_| {},
        );
        assert!(result.is_err());
        assert_eq!(attempts, 2);
    }
    #[test]
    fn last_known_capability_survives_read_failure_but_not_another_monitor() {
        let mut cache = CapabilityCache::default();
        let levels = Levels {
            min: 10,
            max: 210,
            value: 40,
            high_level: true,
        };
        cache.remember("monitor-a::0", levels);
        let failed_read: Result<Levels, String> = Err("transient failure".into());
        assert_eq!(
            failed_read.ok().or_else(|| cache.get("monitor-a::0")),
            Some(levels)
        );
        assert_eq!(cache.get("monitor-b::0"), None);
        cache.remember(
            "invalid",
            Levels {
                max: 0,
                min: 0,
                ..levels
            },
        );
        assert!(cache.get("invalid").is_none());
    }
    #[test]
    fn stale_capabilities_expire() {
        let mut cache = CapabilityCache::default();
        cache.entries.insert(
            "old".into(),
            (
                Levels {
                    min: 0,
                    max: 100,
                    value: 50,
                    high_level: false,
                },
                Instant::now() - Duration::from_secs(1801),
            ),
        );
        assert!(cache.get("old").is_none());
    }
}
