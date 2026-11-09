use crate::model::Action;

pub fn adjusted(current: u32, action: &Action, amount: u32) -> u32 {
    match action {
        Action::Increase => current.saturating_add(amount).min(100),
        Action::Decrease => current.saturating_sub(amount),
        Action::Set => amount.min(100),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn burst_accumulates_without_reading_stale_hardware_values() {
        let mut desired = 40;
        for _ in 0..8 {
            desired = adjusted(desired, &Action::Increase, 5);
        }
        assert_eq!(desired, 80);
    }
    #[test]
    fn opposite_keys_and_clamps_preserve_order() {
        let desired = adjusted(98, &Action::Increase, 5);
        assert_eq!(adjusted(desired, &Action::Decrease, 5), 95);
        assert_eq!(adjusted(2, &Action::Decrease, 5), 0);
    }
}
