use std::thread;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use mouse5_win_core::{Contact, ContactFrame, DriverStatus};
use mouse5_win_driver_client::TouchpadDriverClient;

const ORIGIN_X: i32 = 16_000;
const ORIGIN_Y: i32 = 16_000;
const CONTACT_Y_OFFSETS: [i32; 4] = [-1_200, -400, 400, 1_200];
const DEFAULT_STEPS: u32 = 36;
const DEFAULT_DELAY_MS: u64 = 8;
const DEFAULT_DISTANCE: i32 = 5_200;
const RAW_TO_TOUCH_SCALE: i32 = 12;
const DEFAULT_RAW_DISTANCE: i32 = 430;

fn main() -> Result<()> {
    let command = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "status".to_owned());

    match command.as_str() {
        "status" => print_status(&open_driver()?),
        "reset" => {
            let client = open_driver()?;
            client.reset_contacts()?;
            println!("reset contacts submitted");
            Ok(())
        }
        "swipe-left" => run_swipe(&open_driver()?, -DEFAULT_DISTANCE),
        "swipe-right" => run_swipe(&open_driver()?, DEFAULT_DISTANCE),
        "agent-left" => run_swipe(&open_driver()?, -raw_dx_to_touch_dx(DEFAULT_RAW_DISTANCE)),
        "agent-right" => run_swipe(&open_driver()?, raw_dx_to_touch_dx(DEFAULT_RAW_DISTANCE)),
        "swipe-both" => {
            let client = open_driver()?;
            run_swipe(&client, -DEFAULT_DISTANCE)?;
            thread::sleep(Duration::from_millis(250));
            run_swipe(&client, DEFAULT_DISTANCE)
        }
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => {
            print_help();
            bail!("unknown command: {other}")
        }
    }
}

fn open_driver() -> Result<TouchpadDriverClient> {
    TouchpadDriverClient::open_default().context("failed to open \\\\.\\Mouse5VirtualTouchpad")
}

fn print_status(client: &TouchpadDriverClient) -> Result<()> {
    let status = client.get_status()?;
    println!("{}", format_status(&status));
    Ok(())
}

fn run_swipe(client: &TouchpadDriverClient, distance: i32) -> Result<()> {
    client.reset_contacts()?;
    thread::sleep(Duration::from_millis(24));

    for step in 0..=DEFAULT_STEPS {
        let dx = interpolate_delta(distance, step, DEFAULT_STEPS);
        client.submit_frame(&contact_frame(dx, true, step))?;
        thread::sleep(Duration::from_millis(DEFAULT_DELAY_MS));
    }

    client.submit_frame(&contact_frame(distance, false, DEFAULT_STEPS + 1))?;
    client.reset_contacts()?;
    println!(
        "submitted four-finger {} swipe over {} frames",
        if distance < 0 { "left" } else { "right" },
        DEFAULT_STEPS + 2
    );
    Ok(())
}

fn contact_frame(dx: i32, tip: bool, timestamp: u32) -> ContactFrame {
    let x = clamp_touch_coord(ORIGIN_X + dx);
    let contacts = CONTACT_Y_OFFSETS
        .into_iter()
        .enumerate()
        .map(|(id, y_offset)| Contact {
            id: id as u8,
            tip,
            confidence: true,
            x,
            y: clamp_touch_coord(ORIGIN_Y + y_offset),
            timestamp,
        })
        .collect();
    ContactFrame::with_contacts(contacts)
}

fn interpolate_delta(distance: i32, step: u32, total_steps: u32) -> i32 {
    if total_steps == 0 {
        return distance;
    }
    let t = step as f32 / total_steps as f32;
    (distance as f32 * ease_in_out(t)).round() as i32
}

fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

fn clamp_touch_coord(value: i32) -> u16 {
    value.clamp(0, 32_767) as u16
}

fn raw_dx_to_touch_dx(raw_dx: i32) -> i32 {
    raw_dx.saturating_mul(RAW_TO_TOUCH_SCALE)
}

fn format_status(status: &DriverStatus) -> String {
    format!(
        "version={}, vhf_ready={}, touchpad_enumerated={}, last_error=0x{:08x}, ready={}",
        status.version,
        status.vhf_ready,
        status.touchpad_enumerated,
        status.last_error,
        status.ready()
    )
}

fn print_help() {
    println!("mouse5-win-driver-smoke <command>");
    println!();
    println!("commands:");
    println!("  status       read IOCTL_MOUSE5_GET_STATUS");
    println!("  reset        submit IOCTL_MOUSE5_RESET_CONTACTS");
    println!("  swipe-left   submit a synthetic four-finger left swipe");
    println!("  swipe-right  submit a synthetic four-finger right swipe");
    println!("  agent-left   submit a left swipe using agent raw-dx scaling");
    println!("  agent-right  submit a right swipe using agent raw-dx scaling");
    println!("  swipe-both   submit left, then right");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_reaches_bounds() {
        assert_eq!(interpolate_delta(5_200, 0, 36), 0);
        assert_eq!(interpolate_delta(5_200, 36, 36), 5_200);
        assert_eq!(interpolate_delta(-5_200, 36, 36), -5_200);
    }

    #[test]
    fn contact_frame_has_four_contacts() {
        let frame = contact_frame(100, true, 7);
        assert_eq!(frame.contacts.len(), 4);
        assert!(frame.contacts.iter().all(|contact| contact.tip));
        assert_eq!(frame.contacts[0].timestamp, 7);
    }

    #[test]
    fn agent_scale_matches_default_swipe_distance() {
        assert_eq!(raw_dx_to_touch_dx(DEFAULT_RAW_DISTANCE), 5_160);
    }
}
