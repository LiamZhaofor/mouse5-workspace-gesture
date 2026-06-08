use crate::config::NativeTouchpadConfig;
use crate::gesture::Direction;
use crate::provider::{Contact, ContactFrame};

pub const TOUCH_LOGICAL_MAX: i32 = 32_767;
pub const TOUCH_ORIGIN_X: i32 = 16_384;
pub const TOUCH_ORIGIN_X_LEFT_BIASED: i32 = 8_384;
pub const TOUCH_ORIGIN_X_RIGHT_BIASED: i32 = 24_384;
pub const TOUCH_ORIGIN_Y: i32 = 16_384;
pub const TOUCH_X_OFFSETS: [i32; 4] = [-2_000, -700, 700, 2_000];
pub const TOUCH_Y_OFFSETS: [i32; 4] = [-450, -150, 150, 450];

pub fn raw_dx_to_touch_dx(raw_dx: i32, config: &NativeTouchpadConfig) -> i32 {
    raw_dx
        .saturating_mul(config.raw_to_touch_scale)
        .clamp(-config.live_max_delta, config.live_max_delta)
}

pub fn next_touch_dx(current: i32, target: i32, config: &NativeTouchpadConfig) -> i32 {
    let remaining = target - current;
    if remaining.abs() <= config.max_step_per_frame {
        target
    } else {
        current + remaining.signum() * config.max_step_per_frame
    }
}

pub fn contact_frame(touch_dx: i32, tip: bool, timestamp: u32) -> ContactFrame {
    contact_frame_with_origin(TOUCH_ORIGIN_X, touch_dx, tip, timestamp)
}

pub fn contact_frame_for_direction(
    direction: Direction,
    touch_dx: i32,
    tip: bool,
    timestamp: u32,
) -> ContactFrame {
    contact_frame_with_origin(
        touch_origin_x_for_direction(direction),
        touch_dx,
        tip,
        timestamp,
    )
}

pub fn contact_frame_with_origin(
    origin_x: i32,
    touch_dx: i32,
    tip: bool,
    timestamp: u32,
) -> ContactFrame {
    let contacts = TOUCH_X_OFFSETS
        .into_iter()
        .zip(TOUCH_Y_OFFSETS)
        .enumerate()
        .map(|(idx, (x_offset, y_offset))| Contact {
            id: idx as u8,
            tip,
            confidence: true,
            x: clamp_touch_coord(origin_x + touch_dx + x_offset),
            y: clamp_touch_coord(TOUCH_ORIGIN_Y + y_offset),
            timestamp,
        })
        .collect();
    ContactFrame::with_contacts(contacts)
}

pub fn clamp_touch_coord(value: i32) -> u16 {
    value.clamp(0, TOUCH_LOGICAL_MAX) as u16
}

pub fn touch_origin_x_for_direction(direction: Direction) -> i32 {
    match direction {
        Direction::Left => TOUCH_ORIGIN_X_LEFT_BIASED,
        Direction::Right => TOUCH_ORIGIN_X_RIGHT_BIASED,
    }
}

pub fn touch_origin_x_for_delta(touch_dx: i32) -> i32 {
    if touch_dx < 0 {
        TOUCH_ORIGIN_X_RIGHT_BIASED
    } else if touch_dx > 0 {
        TOUCH_ORIGIN_X_LEFT_BIASED
    } else {
        TOUCH_ORIGIN_X
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_coordinates_are_clamped() {
        assert_eq!(clamp_touch_coord(-1), 0);
        assert_eq!(clamp_touch_coord(10), 10);
        assert_eq!(clamp_touch_coord(70_000), TOUCH_LOGICAL_MAX as u16);
    }

    #[test]
    fn raw_delta_maps_to_bounded_touchpad_delta() {
        let config = NativeTouchpadConfig::default();
        assert_eq!(raw_dx_to_touch_dx(0, &config), 0);
        assert_eq!(raw_dx_to_touch_dx(100, &config), 2_000);
        assert_eq!(raw_dx_to_touch_dx(-100, &config), -2_000);
        assert_eq!(raw_dx_to_touch_dx(10_000, &config), 20_000);
        assert_eq!(raw_dx_to_touch_dx(-10_000, &config), -20_000);
    }

    #[test]
    fn next_touch_frame_tracks_target_when_step_allows() {
        let mut config = NativeTouchpadConfig::default();
        config.max_step_per_frame = 14_000;
        assert_eq!(next_touch_dx(0, 9_000, &config), 9_000);
    }

    #[test]
    fn next_touch_frame_respects_small_step_limit() {
        let mut config = NativeTouchpadConfig::default();
        config.max_step_per_frame = 500;
        assert_eq!(next_touch_dx(0, 9_000, &config), 500);
    }

    #[test]
    fn touchpad_frame_uses_four_stable_contacts() {
        let frame = contact_frame(1_800, true, 9);
        assert_eq!(frame.contacts.len(), 4);
        assert!(frame.contacts.iter().all(|contact| contact.tip));
        assert!(frame.contacts.iter().all(|contact| contact.confidence));
        assert_eq!(frame.contacts[0].x, 16_184);
        assert_eq!(frame.contacts[3].x, 20_184);
        assert_eq!(frame.contacts[0].id, 0);
        assert_eq!(frame.contacts[3].id, 3);
        assert_eq!(frame.contacts[0].timestamp, 9);
    }

    #[test]
    fn direction_biased_origin_gives_more_travel() {
        let left = contact_frame_for_direction(Direction::Left, 20_000, true, 1);
        assert_eq!(left.contacts[0].x, 26_384);
        assert_eq!(left.contacts[3].x, 30_384);

        let right = contact_frame_for_direction(Direction::Right, -20_000, true, 1);
        assert_eq!(right.contacts[0].x, 2_384);
        assert_eq!(right.contacts[3].x, 6_384);
    }
}
