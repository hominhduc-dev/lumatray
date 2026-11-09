use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    pub id: String,
    pub name: String,
    pub display: String,
    pub brightness: Option<u32>,
    pub supported: bool,
    pub error: Option<String>,
    pub method: String,
    pub cached: bool,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub id: String,
    pub shortcut: String,
    pub action: Action,
    pub target: String,
    pub amount: u32,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Increase,
    Decrease,
    Set,
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub bindings: Vec<Binding>,
}

pub fn percent(raw: u32, min: u32, max: u32) -> Result<u32, String> {
    if max <= min {
        return Err("Màn hình trả về khoảng độ sáng không hợp lệ".into());
    }
    Ok(
        (((raw.clamp(min, max) - min) as u64 * 100 + (max - min) as u64 / 2) / (max - min) as u64)
            as u32,
    )
}

pub fn raw_value(value: u32, min: u32, max: u32) -> u32 {
    min + ((value.min(100) as u64 * (max - min) as u64 + 50) / 100) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brightness_nonstandard_range() {
        assert_eq!(percent(60, 20, 220), Ok(20));
        assert_eq!(raw_value(20, 20, 220), 60);
        assert_eq!(percent(999, 20, 220), Ok(100));
        assert!(percent(0, 0, 0).is_err());
    }
    #[test]
    fn brightness_large_range_does_not_overflow() {
        assert_eq!(raw_value(100, 0, u32::MAX), u32::MAX);
        assert_eq!(percent(u32::MAX, 0, u32::MAX), Ok(100));
    }
}
