/// Match Windows monitor interface paths with WMI InstanceName without using
/// the first available panel (which can address the wrong built-in display).
pub fn instance_key(value: &str) -> String {
    let value = value.trim().trim_end_matches('\0').to_ascii_uppercase();
    let value = if let Some(path) = value.strip_prefix("\\\\?\\") {
        path.split('#').take(3).collect::<Vec<_>>().join("\\")
    } else {
        value
    };
    match value.rsplit_once('_') {
        Some((base, suffix))
            if !suffix.is_empty() && suffix.bytes().all(|c| c.is_ascii_digit()) =>
        {
            base.to_owned()
        }
        _ => value,
    }
}

pub fn unique_match<'a>(
    keys: &[String],
    instances: impl Iterator<Item = &'a str>,
) -> Option<usize> {
    let mut matches = instances
        .enumerate()
        .filter(|(_, instance)| keys.iter().any(|key| !key.is_empty() && key == instance));
    let first = matches.next()?.0;
    matches.next().is_none().then_some(first)
}

/// Old unavailable rows did not have a physical index in their saved hotkey ID.
pub fn matches_monitor(id: &str, target: &str) -> bool {
    id.eq_ignore_ascii_case(target)
        || id
            .strip_suffix("::0")
            .is_some_and(|legacy| legacy.eq_ignore_ascii_case(target))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_interface_with_wmi_instance() {
        assert_eq!(
            instance_key(r"\\?\DISPLAY#BOE1234#4&abcd&0&UID265988#{guid}"),
            instance_key(r"DISPLAY\BOE1234\4&abcd&0&UID265988_0")
        );
    }
    #[test]
    fn preserves_distinct_panel_instances() {
        assert_ne!(
            instance_key(r"DISPLAY\BOE1234\A_0"),
            instance_key(r"DISPLAY\BOE1234\B_0")
        );
        assert_eq!(
            instance_key(r"DISPLAY\MODEL_WITH_UNDERSCORE\A_X"),
            r"DISPLAY\MODEL_WITH_UNDERSCORE\A_X"
        );
    }
    #[test]
    fn refuses_ambiguous_wmi_routes() {
        let keys = vec!["DISPLAY\\BOE1234\\A".to_string()];
        assert_eq!(
            unique_match(
                &keys,
                ["DISPLAY\\BOE1234\\B", "DISPLAY\\BOE1234\\A"].into_iter()
            ),
            Some(1)
        );
        assert_eq!(
            unique_match(
                &keys,
                ["DISPLAY\\BOE1234\\A", "DISPLAY\\BOE1234\\A"].into_iter()
            ),
            None
        );
        assert_eq!(
            unique_match(&keys, ["DISPLAY\\BOE1234\\B"].into_iter()),
            None
        );
    }
    #[test]
    fn keeps_legacy_hotkeys_without_matching_other_physical_indices() {
        assert!(matches_monitor("device::0", "DEVICE"));
        assert!(matches_monitor("device::0", "DEVICE::0"));
        assert!(!matches_monitor("device::1", "device"));
        assert!(!matches_monitor("other::0", "device"));
    }
}
