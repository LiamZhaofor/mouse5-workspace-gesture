use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use mouse5_win_core::{
    native_contact_frame_with_origin, native_next_touch_dx, native_raw_dx_to_touch_dx,
    native_touch_origin_x_for_delta, native_touch_origin_x_for_direction, Config, Direction,
    DriverStatus, GestureEvent, GestureOutcome, GestureStateMachine, NativeTouchpadConfig,
};
use mouse5_win_driver_client::TouchpadDriverClient;
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegGetValueW, HKEY, HKEY_CURRENT_USER, REG_VALUE_TYPE, RRF_RT_REG_BINARY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_LEFT, VK_LWIN, VK_RIGHT,
};

const DEFAULT_STEPS: u32 = 36;
const DEFAULT_DELAY_MS: u64 = 8;
const DEFAULT_DISTANCE: i32 = 13_200;
const RAW_TO_TOUCH_SCALE: i32 = 20;
const MAX_LIVE_TOUCH_DELTA: i32 = 20_000;
const DEFAULT_RAW_DISTANCE: i32 = 430;
const VIRTUAL_DESKTOPS_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";
const CURRENT_DESKTOP_VALUE: &str = "CurrentVirtualDesktop";
const DESKTOP_IDS_VALUE: &str = "VirtualDesktopIDs";
const RESTORE_STABLE_FOR: Duration = Duration::from_millis(300);
const RESTORE_STABLE_TIMEOUT: Duration = Duration::from_millis(4_000);

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "status".to_owned());
    let repeat = args
        .next()
        .map(|value| {
            value
                .parse::<u32>()
                .with_context(|| format!("invalid repeat count: {value}"))
        })
        .transpose()?
        .unwrap_or(1)
        .max(1);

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
        "probe" => run_probe(&open_driver()?),
        "agent-probe" => run_agent_probe(&open_driver()?),
        "pipeline-probe" => run_pipeline_probe(&open_driver()?),
        "verify" => run_verify(&open_driver()?, repeat),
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

fn run_verify(client: &TouchpadDriverClient, repeat: u32) -> Result<()> {
    let status = client.get_status()?;
    if !status.ready() {
        bail!("driver is not ready: {}", format_status(&status));
    }

    for round in 1..=repeat {
        println!("verify_round={round}/{repeat} stage=agent-probe");
        run_agent_probe_inner(client, true)?;
        println!("verify_round={round}/{repeat} stage=pipeline-probe");
        run_pipeline_probe_inner(client, true)?;
    }

    println!("verify_ok repeat={repeat}");
    Ok(())
}

fn run_swipe(client: &TouchpadDriverClient, distance: i32) -> Result<()> {
    client.reset_contacts()?;
    thread::sleep(Duration::from_millis(24));

    for step in 0..=DEFAULT_STEPS {
        let dx = interpolate_delta(distance, step, DEFAULT_STEPS);
        let origin_x = native_touch_origin_x_for_delta(distance);
        client.submit_frame(&native_contact_frame_with_origin(origin_x, dx, true, step))?;
        thread::sleep(Duration::from_millis(DEFAULT_DELAY_MS));
    }

    client.submit_frame(&native_contact_frame_with_origin(
        native_touch_origin_x_for_delta(distance),
        distance,
        false,
        DEFAULT_STEPS + 1,
    ))?;
    println!(
        "submitted four-finger {} swipe over {} frames",
        if distance < 0 { "left" } else { "right" },
        DEFAULT_STEPS + 2
    );
    Ok(())
}

fn run_probe(client: &TouchpadDriverClient) -> Result<()> {
    let original = VirtualDesktopState::read().context("failed to read virtual desktop state")?;
    let start = bidirectional_probe_start(&original);
    restore_desktop(client, &start)?;
    println!(
        "virtual_desktops={}, start_index={}, start_id={}",
        start.desktop_count(),
        start.current_index_text(),
        guid_bytes_text(&start.current)
    );
    if start.desktop_count() < 2 {
        bail!("probe needs at least two virtual desktops");
    }

    let cases = [
        ProbeCase::new("short_live_right", 6_000, 34, 10),
        ProbeCase::new("medium_live_right", 9_000, 46, 10),
        ProbeCase::new("long_live_right", 12_000, 58, 10),
        ProbeCase::new("commit_live_right", 13_200, 64, 10),
        ProbeCase::new("edge_live_right", 14_000, 70, 10),
        ProbeCase::new("fast_long_right", 12_000, 32, 6),
        ProbeCase::new("long_live_left", -12_000, 58, 10),
        ProbeCase::new("commit_live_left", -13_200, 64, 10),
        ProbeCase::new("edge_live_left", -14_000, 70, 10),
        ProbeCase::new("fast_edge_left", -14_000, 24, 6),
    ];

    for case in cases {
        let before = restore_probe_start(client, &start)?;
        let outcome = run_probe_case(client, &before, case)?;
        println!(
            "case={} distance={} steps={} delay_ms={} changed={} phase={} unstable={} frame={} before={} after={} submitted_delta={} reset_delta={}",
            case.name,
            case.distance,
            case.steps,
            case.delay_ms,
            outcome.changed,
            outcome.phase,
            outcome.unstable(),
            outcome.frame_text(),
            before.current_index_text(),
            outcome.after.current_index_text(),
            outcome.submitted_frames_delta,
            outcome.reset_frames_delta
        );
    }

    restore_desktop(client, &original)?;
    Ok(())
}

fn run_agent_probe(client: &TouchpadDriverClient) -> Result<()> {
    run_agent_probe_inner(client, false)
}

fn run_agent_probe_inner(client: &TouchpadDriverClient, strict: bool) -> Result<()> {
    let config_path = default_config_path();
    let config = load_agent_config(config_path.as_ref())?.sanitized();
    let native = config.native_touchpad;
    let original = VirtualDesktopState::read().context("failed to read virtual desktop state")?;
    let start = bidirectional_probe_start(&original);
    restore_desktop(client, &start)?;
    println!(
        "agent_config={}, raw_to_touch_scale={}, live_max_delta={}, max_step_per_frame={}, frame_interval_ms={}",
        config_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "default".to_owned()),
        native.raw_to_touch_scale,
        native.live_max_delta,
        native.max_step_per_frame,
        native.frame_interval_ms
    );
    println!(
        "virtual_desktops={}, start_index={}, start_id={}",
        start.desktop_count(),
        start.current_index_text(),
        guid_bytes_text(&start.current)
    );
    if start.desktop_count() < 2 {
        bail!("agent-probe needs at least two virtual desktops");
    }

    let directions = valid_agent_probe_directions(&start);
    let cases = [
        AgentProbeCase::new("short_drag", 220, 260, 0),
        AgentProbeCase::new("medium_drag", 350, 320, 80),
        AgentProbeCase::new("long_drag", 500, 420, 120),
        AgentProbeCase::new("fast_long_drag", 500, 180, 0),
        AgentProbeCase::new("long_hold_drag", 500, 420, 500),
        AgentProbeCase::new("saturation_hold_drag", 1_100, 720, 500),
    ];

    let mut failures = Vec::new();
    for (direction_name, sign) in directions {
        for case in cases {
            let before = restore_probe_start(client, &start)?;
            let signed_case = case.with_sign(sign);
            let outcome = run_agent_probe_case(client, &before, &native, signed_case)?;
            let expected = expected_desktop_after_delta(&before, signed_case.raw_dx);
            println!(
                "case={} direction={} raw_dx={} target_touch_dx={} sent_touch_dx={} drained={} changed={} phase={} unstable={} frame={} before={} after={} expected={} submitted_delta={} reset_delta={}",
                case.name,
                direction_name,
                signed_case.raw_dx,
                outcome.target_touch_dx,
                outcome.sent_touch_dx,
                outcome.drained,
                outcome.changed,
                outcome.phase,
                outcome.unstable(),
                outcome.frame_text(),
                before.current_index_text(),
                outcome.after.current_index_text(),
                expected_index_text(&before, expected),
                outcome.submitted_frames_delta,
                outcome.reset_frames_delta
            );
            if strict {
                if let Some(failure) = strict_probe_failure(
                    "agent-probe",
                    case.name,
                    direction_name,
                    signed_case.raw_dx,
                    &before,
                    &outcome.after,
                    outcome.changed,
                    outcome.phase,
                    expected,
                ) {
                    failures.push(failure);
                }
            }
        }
    }

    restore_desktop(client, &original)?;
    if !failures.is_empty() {
        bail!("agent-probe strict failed:\n{}", failures.join("\n"));
    }
    Ok(())
}

fn run_pipeline_probe(client: &TouchpadDriverClient) -> Result<()> {
    run_pipeline_probe_inner(client, false)
}

fn run_pipeline_probe_inner(client: &TouchpadDriverClient, strict: bool) -> Result<()> {
    let config_path = default_config_path();
    let config = load_agent_config(config_path.as_ref())?.sanitized();
    let original = VirtualDesktopState::read().context("failed to read virtual desktop state")?;
    let start = bidirectional_probe_start(&original);
    restore_desktop(client, &start)?;
    println!(
        "pipeline_config={}, drag_threshold={}, commit_distance={}, raw_to_touch_scale={}, live_max_delta={}, max_step_per_frame={}, frame_interval_ms={}",
        config_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "default".to_owned()),
        config.input.drag_threshold,
        config.gesture.commit_distance,
        config.native_touchpad.raw_to_touch_scale,
        config.native_touchpad.live_max_delta,
        config.native_touchpad.max_step_per_frame,
        config.native_touchpad.frame_interval_ms
    );
    println!(
        "virtual_desktops={}, start_index={}, start_id={}",
        start.desktop_count(),
        start.current_index_text(),
        guid_bytes_text(&start.current)
    );
    if start.desktop_count() < 2 {
        bail!("pipeline-probe needs at least two virtual desktops");
    }

    let directions = valid_agent_probe_directions(&start);
    let cases = [
        AgentProbeCase::new("threshold_drag", 120, 220, 0),
        AgentProbeCase::new("short_drag", 220, 260, 0),
        AgentProbeCase::new("medium_drag", 350, 320, 80),
        AgentProbeCase::new("long_drag", 500, 420, 120),
        AgentProbeCase::new("fast_long_drag", 500, 180, 0),
        AgentProbeCase::new("long_hold_drag", 500, 420, 500),
        AgentProbeCase::new("saturation_hold_drag", 1_100, 720, 500),
    ];

    let mut failures = Vec::new();
    for (direction_name, sign) in directions {
        for case in cases {
            let before = restore_probe_start(client, &start)?;
            let signed_case = case.with_sign(sign);
            let outcome = run_pipeline_probe_case(client, &before, &config, signed_case)?;
            let expected = expected_desktop_after_delta(&before, signed_case.raw_dx);
            println!(
                "case={} direction={} raw_dx={} machine_outcome={} target_touch_dx={} sent_touch_dx={} drained={} changed={} phase={} unstable={} frame={} before={} after={} expected={} submitted_delta={} reset_delta={}",
                case.name,
                direction_name,
                signed_case.raw_dx,
                outcome.machine_outcome,
                outcome.target_touch_dx,
                outcome.sent_touch_dx,
                outcome.drained,
                outcome.changed,
                outcome.phase,
                outcome.unstable(),
                outcome.frame_text(),
                before.current_index_text(),
                outcome.after.current_index_text(),
                expected_index_text(&before, expected),
                outcome.submitted_frames_delta,
                outcome.reset_frames_delta
            );
            if strict {
                if let Some(failure) = strict_probe_failure(
                    "pipeline-probe",
                    case.name,
                    direction_name,
                    signed_case.raw_dx,
                    &before,
                    &outcome.after,
                    outcome.changed,
                    outcome.phase,
                    expected,
                ) {
                    failures.push(failure);
                }
            }
        }
    }

    restore_desktop(client, &original)?;
    if !failures.is_empty() {
        bail!("pipeline-probe strict failed:\n{}", failures.join("\n"));
    }
    Ok(())
}

fn run_pipeline_probe_case(
    client: &TouchpadDriverClient,
    before: &VirtualDesktopState,
    config: &Config,
    case: AgentProbeCase,
) -> Result<PipelineProbeOutcome> {
    let status_before = client.get_status()?;
    let mut machine = GestureStateMachine::new(config.clone());
    let mut native = SmokeNativeTouch::new(config.native_touchpad.clone());
    let mut changed_phase = ProbePhase::None;
    let mut changed_frame = None;
    let mut last_machine_outcome = "none".to_owned();

    apply_pipeline_outcome(
        client,
        &mut native,
        machine.handle(GestureEvent::ButtonDown { timestamp_ms: 0 }),
        &mut last_machine_outcome,
    )?;

    let steps = (case.drag_ms / config.native_touchpad.frame_interval_ms).max(1) as u32;
    let mut previous_total = 0;
    for step in 1..=steps {
        let progress = step as f32 / steps as f32;
        let total = (case.raw_dx as f32 * ease_in_out(progress)).round() as i32;
        let delta = total - previous_total;
        previous_total = total;
        let timestamp_ms = step as u64 * config.native_touchpad.frame_interval_ms;
        let outcome = machine.handle(GestureEvent::RawDelta {
            dx: delta,
            dy: 0,
            timestamp_ms,
            device: Some("pipeline-probe".to_owned()),
        });
        apply_pipeline_outcome(client, &mut native, outcome, &mut last_machine_outcome)?;
        thread::sleep(Duration::from_millis(
            config.native_touchpad.frame_interval_ms,
        ));
        if changed_phase == ProbePhase::None {
            let current = VirtualDesktopState::read()?;
            if current.current != before.current {
                changed_phase = ProbePhase::DuringDown;
                changed_frame = Some(native.frame_timestamp);
            }
        }
    }

    let hold_steps = case.hold_after_ms / config.native_touchpad.frame_interval_ms;
    for _ in 0..hold_steps {
        native.tick(client)?;
        thread::sleep(Duration::from_millis(
            config.native_touchpad.frame_interval_ms,
        ));
        if changed_phase == ProbePhase::None {
            let current = VirtualDesktopState::read()?;
            if current.current != before.current {
                changed_phase = ProbePhase::DuringDown;
                changed_frame = Some(native.frame_timestamp);
            }
        }
    }

    let release_timestamp = case.drag_ms + case.hold_after_ms;
    let outcome = machine.handle(GestureEvent::ButtonUp {
        timestamp_ms: release_timestamp,
    });
    apply_pipeline_outcome(client, &mut native, outcome, &mut last_machine_outcome)?;

    if changed_phase == ProbePhase::None {
        let poll_started = Instant::now();
        while poll_started.elapsed() < Duration::from_millis(1_500) {
            thread::sleep(Duration::from_millis(50));
            let current = VirtualDesktopState::read()?;
            if current.current != before.current {
                changed_phase = ProbePhase::AfterUp;
                break;
            }
        }
    }

    thread::sleep(Duration::from_millis(150));
    let after = VirtualDesktopState::read()?;
    let status_after = client.get_status()?;
    Ok(PipelineProbeOutcome {
        changed: after.current != before.current,
        phase: changed_phase,
        frame: changed_frame,
        after,
        target_touch_dx: native.target_touch_dx,
        sent_touch_dx: native.last_touch_dx,
        drained: native.last_touch_dx == native.target_touch_dx,
        machine_outcome: last_machine_outcome,
        submitted_frames_delta: status_after
            .submitted_frames
            .saturating_sub(status_before.submitted_frames),
        reset_frames_delta: status_after
            .reset_frames
            .saturating_sub(status_before.reset_frames),
    })
}

fn run_agent_probe_case(
    client: &TouchpadDriverClient,
    before: &VirtualDesktopState,
    config: &NativeTouchpadConfig,
    case: AgentProbeCase,
) -> Result<AgentProbeOutcome> {
    let status_before = client.get_status()?;
    client.reset_contacts()?;
    thread::sleep(Duration::from_millis(40));

    let frame_interval = Duration::from_millis(config.frame_interval_ms);
    let drag_steps = (case.drag_ms / config.frame_interval_ms).max(1) as u32;
    let hold_steps = (case.hold_after_ms / config.frame_interval_ms) as u32;
    let mut timestamp = 1u32;
    let mut sent_touch_dx = 0;
    let mut target_touch_dx = 0;
    let mut changed_phase = ProbePhase::None;
    let mut changed_frame = None;
    let origin_x = native_touch_origin_x_for_delta(case.raw_dx);

    client.submit_frame(&native_contact_frame_with_origin(
        origin_x,
        sent_touch_dx,
        true,
        timestamp,
    ))?;
    thread::sleep(frame_interval);

    for step in 1..=drag_steps {
        let progress = step as f32 / drag_steps as f32;
        let raw_dx = (case.raw_dx as f32 * ease_in_out(progress)).round() as i32;
        target_touch_dx = raw_dx_to_agent_touch_dx(raw_dx, config);
        sent_touch_dx = next_limited_touch_dx(sent_touch_dx, target_touch_dx, config);
        timestamp = timestamp.saturating_add(1);
        client.submit_frame(&native_contact_frame_with_origin(
            origin_x,
            sent_touch_dx,
            true,
            timestamp,
        ))?;
        thread::sleep(frame_interval);
        if changed_phase == ProbePhase::None {
            let current = VirtualDesktopState::read()?;
            if current.current != before.current {
                changed_phase = ProbePhase::DuringDown;
                changed_frame = Some(timestamp);
            }
        }
    }

    for _ in 0..hold_steps {
        let next = next_limited_touch_dx(sent_touch_dx, target_touch_dx, config);
        sent_touch_dx = next;
        timestamp = timestamp.saturating_add(1);
        client.submit_frame(&native_contact_frame_with_origin(
            origin_x,
            sent_touch_dx,
            true,
            timestamp,
        ))?;
        thread::sleep(frame_interval);
        if changed_phase == ProbePhase::None {
            let current = VirtualDesktopState::read()?;
            if current.current != before.current {
                changed_phase = ProbePhase::DuringDown;
                changed_frame = Some(timestamp);
            }
        }
    }

    timestamp = timestamp.saturating_add(1);
    client.submit_frame(&native_contact_frame_with_origin(
        origin_x,
        sent_touch_dx,
        false,
        timestamp,
    ))?;

    if changed_phase == ProbePhase::None {
        let poll_started = Instant::now();
        while poll_started.elapsed() < Duration::from_millis(1_500) {
            thread::sleep(Duration::from_millis(50));
            let current = VirtualDesktopState::read()?;
            if current.current != before.current {
                changed_phase = ProbePhase::AfterUp;
                break;
            }
        }
    }

    thread::sleep(Duration::from_millis(150));
    let after = VirtualDesktopState::read()?;
    let status_after = client.get_status()?;
    Ok(AgentProbeOutcome {
        changed: after.current != before.current,
        phase: changed_phase,
        frame: changed_frame,
        after,
        target_touch_dx,
        sent_touch_dx,
        drained: sent_touch_dx == target_touch_dx,
        submitted_frames_delta: status_after
            .submitted_frames
            .saturating_sub(status_before.submitted_frames),
        reset_frames_delta: status_after
            .reset_frames
            .saturating_sub(status_before.reset_frames),
    })
}

fn run_probe_case(
    client: &TouchpadDriverClient,
    before: &VirtualDesktopState,
    case: ProbeCase,
) -> Result<ProbeOutcome> {
    let status_before = client.get_status()?;
    client.reset_contacts()?;
    thread::sleep(Duration::from_millis(40));

    let mut changed_phase = ProbePhase::None;
    let mut changed_frame = None;
    let origin_x = native_touch_origin_x_for_delta(case.distance);

    for step in 0..=case.steps {
        let dx = interpolate_delta(case.distance, step, case.steps);
        client.submit_frame(&native_contact_frame_with_origin(origin_x, dx, true, step))?;
        thread::sleep(Duration::from_millis(case.delay_ms));
        let current = VirtualDesktopState::read()?;
        if current.current != before.current {
            changed_phase = ProbePhase::DuringDown;
            changed_frame = Some(step);
            break;
        }
    }

    client.submit_frame(&native_contact_frame_with_origin(
        origin_x,
        case.distance,
        false,
        case.steps + 1,
    ))?;

    if matches!(changed_phase, ProbePhase::None) {
        let poll_started = Instant::now();
        while poll_started.elapsed() < Duration::from_millis(1_500) {
            thread::sleep(Duration::from_millis(50));
            let current = VirtualDesktopState::read()?;
            if current.current != before.current {
                changed_phase = ProbePhase::AfterUp;
                break;
            }
        }
    }

    thread::sleep(Duration::from_millis(150));
    let after = VirtualDesktopState::read()?;
    let status_after = client.get_status()?;
    Ok(ProbeOutcome {
        changed: after.current != before.current,
        phase: changed_phase,
        frame: changed_frame,
        after,
        submitted_frames_delta: status_after
            .submitted_frames
            .saturating_sub(status_before.submitted_frames),
        reset_frames_delta: status_after
            .reset_frames
            .saturating_sub(status_before.reset_frames),
    })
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

fn raw_dx_to_touch_dx(raw_dx: i32) -> i32 {
    native_raw_dx_to_touch_dx(
        raw_dx,
        &NativeTouchpadConfig {
            raw_to_touch_scale: RAW_TO_TOUCH_SCALE,
            live_max_delta: MAX_LIVE_TOUCH_DELTA,
            ..NativeTouchpadConfig::default()
        },
    )
}

fn format_status(status: &DriverStatus) -> String {
    format!(
        "version={}, vhf_ready={}, touchpad_enumerated={}, last_error=0x{:08x}, ready={}, input_mode={}, surface_switch={}, button_switch={}, submitted_frames={}, reset_frames={}, feature_gets={}, feature_sets={}, last_feature_report_id=0x{:02x}, last_scan_time={}, last_contact_count={}, last_tip_mask=0x{:x}",
        status.version,
        status.vhf_ready,
        status.touchpad_enumerated,
        status.last_error,
        status.ready(),
        status.input_mode,
        status.surface_switch,
        status.button_switch,
        status.submitted_frames,
        status.reset_frames,
        status.feature_get_count,
        status.feature_set_count,
        status.last_feature_report_id,
        status.last_input_scan_time,
        status.last_input_contact_count,
        status.last_input_tip_mask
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
    println!("  probe        run native swipe probes and detect desktop changes");
    println!("  agent-probe  simulate current agent config and detect desktop changes");
    println!("  pipeline-probe replay GestureStateMachine -> native injection");
    println!("  verify [n]   run strict agent + pipeline probes n times");
    println!("  swipe-both   submit left, then right");
}

#[derive(Debug, Copy, Clone)]
struct ProbeCase {
    name: &'static str,
    distance: i32,
    steps: u32,
    delay_ms: u64,
}

impl ProbeCase {
    const fn new(name: &'static str, distance: i32, steps: u32, delay_ms: u64) -> Self {
        Self {
            name,
            distance,
            steps,
            delay_ms,
        }
    }
}

#[derive(Debug)]
struct ProbeOutcome {
    changed: bool,
    phase: ProbePhase,
    frame: Option<u32>,
    after: VirtualDesktopState,
    submitted_frames_delta: u32,
    reset_frames_delta: u32,
}

impl ProbeOutcome {
    fn frame_text(&self) -> String {
        self.frame
            .map(|frame| frame.to_string())
            .unwrap_or_else(|| "-".to_owned())
    }

    fn unstable(&self) -> bool {
        self.phase == ProbePhase::DuringDown || !self.changed
    }
}

#[derive(Debug, Copy, Clone)]
struct AgentProbeCase {
    name: &'static str,
    raw_dx: i32,
    drag_ms: u64,
    hold_after_ms: u64,
}

impl AgentProbeCase {
    const fn new(name: &'static str, raw_dx: i32, drag_ms: u64, hold_after_ms: u64) -> Self {
        Self {
            name,
            raw_dx,
            drag_ms,
            hold_after_ms,
        }
    }

    fn with_sign(self, sign: i32) -> Self {
        Self {
            raw_dx: self.raw_dx.abs() * sign.signum(),
            ..self
        }
    }
}

#[derive(Debug)]
struct AgentProbeOutcome {
    changed: bool,
    phase: ProbePhase,
    frame: Option<u32>,
    after: VirtualDesktopState,
    target_touch_dx: i32,
    sent_touch_dx: i32,
    drained: bool,
    submitted_frames_delta: u32,
    reset_frames_delta: u32,
}

impl AgentProbeOutcome {
    fn frame_text(&self) -> String {
        self.frame
            .map(|frame| frame.to_string())
            .unwrap_or_else(|| "-".to_owned())
    }

    fn unstable(&self) -> bool {
        self.phase == ProbePhase::DuringDown || !self.changed
    }
}

#[derive(Debug)]
struct PipelineProbeOutcome {
    changed: bool,
    phase: ProbePhase,
    frame: Option<u32>,
    after: VirtualDesktopState,
    target_touch_dx: i32,
    sent_touch_dx: i32,
    drained: bool,
    machine_outcome: String,
    submitted_frames_delta: u32,
    reset_frames_delta: u32,
}

impl PipelineProbeOutcome {
    fn frame_text(&self) -> String {
        self.frame
            .map(|frame| frame.to_string())
            .unwrap_or_else(|| "-".to_owned())
    }

    fn unstable(&self) -> bool {
        self.phase == ProbePhase::DuringDown || !self.changed
    }
}

#[derive(Debug)]
struct SmokeNativeTouch {
    config: NativeTouchpadConfig,
    last_touch_dx: i32,
    target_touch_dx: i32,
    origin_x: i32,
    frame_timestamp: u32,
    active: bool,
}

impl SmokeNativeTouch {
    fn new(config: NativeTouchpadConfig) -> Self {
        Self {
            config,
            last_touch_dx: 0,
            target_touch_dx: 0,
            origin_x: mouse5_win_core::native_touchpad::TOUCH_ORIGIN_X,
            frame_timestamp: 0,
            active: false,
        }
    }

    fn begin(&mut self, client: &TouchpadDriverClient, direction_hint: Direction) -> Result<()> {
        client.reset_contacts()?;
        thread::sleep(Duration::from_millis(40));
        self.last_touch_dx = 0;
        self.target_touch_dx = 0;
        self.origin_x = native_touch_origin_x_for_direction(direction_hint);
        self.frame_timestamp = 1;
        self.active = true;
        client.submit_frame(&native_contact_frame_with_origin(
            self.origin_x,
            0,
            true,
            self.frame_timestamp,
        ))?;
        Ok(())
    }

    fn update(&mut self, client: &TouchpadDriverClient, raw_dx: i32) -> Result<()> {
        self.target_touch_dx = native_raw_dx_to_touch_dx(raw_dx, &self.config);
        self.tick(client)
    }

    fn tick(&mut self, client: &TouchpadDriverClient) -> Result<()> {
        if !self.active {
            return Ok(());
        }
        let next = native_next_touch_dx(self.last_touch_dx, self.target_touch_dx, &self.config);
        self.last_touch_dx = next;
        self.frame_timestamp = self.frame_timestamp.saturating_add(1);
        client.submit_frame(&native_contact_frame_with_origin(
            self.origin_x,
            self.last_touch_dx,
            true,
            self.frame_timestamp,
        ))?;
        Ok(())
    }

    fn end(&mut self, client: &TouchpadDriverClient) -> Result<()> {
        if !self.active {
            return Ok(());
        }
        self.frame_timestamp = self.frame_timestamp.saturating_add(1);
        client.submit_frame(&native_contact_frame_with_origin(
            self.origin_x,
            self.last_touch_dx,
            false,
            self.frame_timestamp,
        ))?;
        self.active = false;
        Ok(())
    }
}

fn apply_pipeline_outcome(
    client: &TouchpadDriverClient,
    native: &mut SmokeNativeTouch,
    outcome: GestureOutcome,
    last_machine_outcome: &mut String,
) -> Result<()> {
    *last_machine_outcome = format_gesture_outcome(&outcome);
    match outcome {
        GestureOutcome::None | GestureOutcome::ClickTaskView => Ok(()),
        GestureOutcome::BeginDrag {
            dx, direction_hint, ..
        } => {
            native.begin(client, direction_hint)?;
            native.update(client, dx)
        }
        GestureOutcome::UpdateDrag { dx, .. } => native.update(client, dx),
        GestureOutcome::Commit(_) | GestureOutcome::CancelDrag(_) => native.end(client),
    }
}

fn format_gesture_outcome(outcome: &GestureOutcome) -> String {
    match outcome {
        GestureOutcome::None => "none".to_owned(),
        GestureOutcome::ClickTaskView => "click".to_owned(),
        GestureOutcome::BeginDrag { dx, dy, .. } => format!("begin(dx={dx},dy={dy})"),
        GestureOutcome::UpdateDrag { dx, dy, .. } => format!("update(dx={dx},dy={dy})"),
        GestureOutcome::Commit(direction) => format!("commit({direction:?})"),
        GestureOutcome::CancelDrag(reason) => format!("cancel({reason})"),
    }
}

#[derive(Debug, Copy, Clone)]
enum ProbePhase {
    None,
    DuringDown,
    AfterUp,
}

impl PartialEq for ProbePhase {
    fn eq(&self, other: &Self) -> bool {
        matches!(
            (self, other),
            (Self::None, Self::None)
                | (Self::DuringDown, Self::DuringDown)
                | (Self::AfterUp, Self::AfterUp)
        )
    }
}

impl std::fmt::Display for ProbePhase {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::None => "none",
            Self::DuringDown => "during_down",
            Self::AfterUp => "after_up",
        };
        formatter.write_str(text)
    }
}

#[derive(Debug, Clone)]
struct VirtualDesktopState {
    current: [u8; 16],
    desktops: Vec<[u8; 16]>,
}

impl VirtualDesktopState {
    fn read() -> Result<Self> {
        let current = read_registry_binary(
            HKEY_CURRENT_USER,
            VIRTUAL_DESKTOPS_KEY,
            CURRENT_DESKTOP_VALUE,
        )
        .context("CurrentVirtualDesktop")?;
        let desktops =
            read_registry_binary(HKEY_CURRENT_USER, VIRTUAL_DESKTOPS_KEY, DESKTOP_IDS_VALUE)
                .context("VirtualDesktopIDs")?;
        Ok(Self {
            current: guid_from_slice(&current).context("CurrentVirtualDesktop is not a GUID")?,
            desktops: desktops
                .chunks_exact(16)
                .map(|chunk| guid_from_slice(chunk).expect("chunk size is 16"))
                .collect(),
        })
    }

    fn desktop_count(&self) -> usize {
        self.desktops.len()
    }

    fn current_index(&self) -> Option<usize> {
        self.desktops
            .iter()
            .position(|desktop| *desktop == self.current)
    }

    fn current_index_text(&self) -> String {
        self.current_index()
            .map(|index| index.to_string())
            .unwrap_or_else(|| "unknown".to_owned())
    }
}

fn restore_desktop(client: &TouchpadDriverClient, target: &VirtualDesktopState) -> Result<()> {
    let attempts = target.desktop_count().max(1) * 2 + 2;
    for _ in 0..attempts {
        client.reset_contacts()?;
        thread::sleep(Duration::from_millis(80));

        let current = VirtualDesktopState::read()?;
        if current.current == target.current {
            if wait_for_desktop_stable(&target.current, RESTORE_STABLE_FOR, RESTORE_STABLE_TIMEOUT)
                .is_ok()
            {
                return Ok(());
            }
            continue;
        }

        let current_index = current.current_index().with_context(|| {
            format!(
                "current desktop {} is not in VirtualDesktopIDs",
                guid_bytes_text(&current.current)
            )
        })?;
        let target_index = current
            .desktops
            .iter()
            .position(|desktop| *desktop == target.current)
            .with_context(|| {
                format!(
                    "target desktop {} is not in VirtualDesktopIDs",
                    guid_bytes_text(&target.current)
                )
            })?;

        if current_index < target_index {
            submit_restore_swipe(client, -DEFAULT_DISTANCE)?;
        } else {
            submit_restore_swipe(client, DEFAULT_DISTANCE)?;
        }
        if wait_for_desktop(&target.current, Duration::from_millis(2_000))?
            && wait_for_desktop_stable(&target.current, RESTORE_STABLE_FOR, RESTORE_STABLE_TIMEOUT)
                .is_ok()
        {
            return Ok(());
        }

        let current = VirtualDesktopState::read()?;
        if let Some(current_index) = current.current_index() {
            if current_index < target_index {
                send_key_chord(&[VK_CONTROL, VK_LWIN, VK_RIGHT])?;
            } else if current_index > target_index {
                send_key_chord(&[VK_CONTROL, VK_LWIN, VK_LEFT])?;
            }
            if wait_for_desktop(&target.current, Duration::from_millis(2_000))?
                && wait_for_desktop_stable(
                    &target.current,
                    RESTORE_STABLE_FOR,
                    RESTORE_STABLE_TIMEOUT,
                )
                .is_ok()
            {
                return Ok(());
            }
        }
    }
    let current = VirtualDesktopState::read()?;
    bail!(
        "failed to restore desktop target={} current={}",
        guid_bytes_text(&target.current),
        guid_bytes_text(&current.current)
    )
}

fn submit_restore_swipe(client: &TouchpadDriverClient, distance: i32) -> Result<()> {
    client.reset_contacts()?;
    thread::sleep(Duration::from_millis(40));
    let origin_x = native_touch_origin_x_for_delta(distance);
    for step in 0..=DEFAULT_STEPS {
        let dx = interpolate_delta(distance, step, DEFAULT_STEPS);
        client.submit_frame(&native_contact_frame_with_origin(origin_x, dx, true, step))?;
        thread::sleep(Duration::from_millis(DEFAULT_DELAY_MS));
    }
    client.submit_frame(&native_contact_frame_with_origin(
        origin_x,
        distance,
        false,
        DEFAULT_STEPS + 1,
    ))?;
    thread::sleep(Duration::from_millis(250));
    Ok(())
}

fn restore_probe_start(
    client: &TouchpadDriverClient,
    target: &VirtualDesktopState,
) -> Result<VirtualDesktopState> {
    for _ in 0..3 {
        client.reset_contacts()?;
        thread::sleep(Duration::from_millis(250));
        restore_desktop(client, target)?;
        let current = VirtualDesktopState::read()?;
        if current.current == target.current {
            return Ok(current);
        }
        thread::sleep(Duration::from_millis(300));
    }
    let current = VirtualDesktopState::read()?;
    bail!(
        "probe start mismatch target={} current={}",
        guid_bytes_text(&target.current),
        guid_bytes_text(&current.current)
    )
}

fn wait_for_desktop(target: &[u8; 16], timeout: Duration) -> Result<bool> {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if VirtualDesktopState::read()?.current == *target {
            return Ok(true);
        }
        thread::sleep(Duration::from_millis(80));
    }
    Ok(false)
}

fn wait_for_desktop_stable(
    target: &[u8; 16],
    stable_for: Duration,
    timeout: Duration,
) -> Result<()> {
    let started = Instant::now();
    let mut stable_since: Option<Instant> = None;
    while started.elapsed() < timeout {
        if VirtualDesktopState::read()?.current == *target {
            let since = stable_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= stable_for {
                return Ok(());
            }
        } else {
            stable_since = None;
        }
        thread::sleep(Duration::from_millis(80));
    }
    bail!(
        "desktop {} did not stay stable for {}ms",
        guid_bytes_text(target),
        stable_for.as_millis()
    )
}

fn valid_agent_probe_directions(state: &VirtualDesktopState) -> Vec<(&'static str, i32)> {
    let Some(index) = state.current_index() else {
        return vec![("negative_raw", -1), ("positive_raw", 1)];
    };
    let mut directions = Vec::new();
    if index + 1 < state.desktop_count() {
        directions.push(("next_desktop", -1));
    }
    if index > 0 {
        directions.push(("previous_desktop", 1));
    }
    if directions.is_empty() {
        directions.push(("boundary", -1));
    }
    directions
}

fn expected_desktop_after_delta(state: &VirtualDesktopState, dx: i32) -> Option<[u8; 16]> {
    let index = state.current_index()?;
    let expected_index = if dx < 0 {
        index.checked_add(1)?
    } else if dx > 0 {
        index.checked_sub(1)?
    } else {
        index
    };
    state.desktops.get(expected_index).copied()
}

fn expected_index_text(state: &VirtualDesktopState, expected: Option<[u8; 16]>) -> String {
    expected
        .and_then(|desktop| state.desktops.iter().position(|item| *item == desktop))
        .map(|index| index.to_string())
        .unwrap_or_else(|| "none".to_owned())
}

fn strict_probe_failure(
    probe: &'static str,
    case_name: &'static str,
    direction_name: &'static str,
    raw_dx: i32,
    before: &VirtualDesktopState,
    after: &VirtualDesktopState,
    changed: bool,
    phase: ProbePhase,
    expected: Option<[u8; 16]>,
) -> Option<String> {
    let expected_reached = expected
        .map(|desktop| after.current == desktop)
        .unwrap_or(false);
    if changed && phase == ProbePhase::AfterUp && expected_reached {
        return None;
    }

    Some(format!(
        "{probe} case={case_name} direction={direction_name} raw_dx={raw_dx} changed={changed} phase={phase} before={} after={} expected={}",
        before.current_index_text(),
        after.current_index_text(),
        expected_index_text(before, expected)
    ))
}

fn bidirectional_probe_start(original: &VirtualDesktopState) -> VirtualDesktopState {
    if original.desktop_count() < 3 {
        return original.clone();
    }
    let mut start = original.clone();
    let middle_index = original.desktop_count() / 2;
    start.current = original.desktops[middle_index];
    start
}

fn load_agent_config(path: Option<&PathBuf>) -> Result<Config> {
    let Some(path) = path else {
        return Ok(Config::default());
    };
    if !path.exists() {
        return Ok(Config::default());
    }
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read config {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("failed to parse config {}", path.display()))
}

fn default_config_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|path| path.join("Mouse5WorkspaceGesture").join("config.toml"))
}

fn raw_dx_to_agent_touch_dx(raw_dx: i32, config: &NativeTouchpadConfig) -> i32 {
    native_raw_dx_to_touch_dx(raw_dx, config)
}

fn next_limited_touch_dx(current: i32, target: i32, config: &NativeTouchpadConfig) -> i32 {
    native_next_touch_dx(current, target, config)
}

fn read_registry_binary(root: HKEY, subkey: &str, value: &str) -> Result<Vec<u8>> {
    let subkey = wide_null(subkey);
    let value = wide_null(value);
    let mut value_type = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_BINARY,
            Some(&mut value_type),
            None,
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        bail!("RegGetValueW size failed: {}", status.0);
    }
    let mut bytes = vec![0u8; size as usize];
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_BINARY,
            Some(&mut value_type),
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        bail!("RegGetValueW data failed: {}", status.0);
    }
    bytes.truncate(size as usize);
    Ok(bytes)
}

fn guid_from_slice(bytes: &[u8]) -> Option<[u8; 16]> {
    bytes.try_into().ok()
}

fn guid_bytes_text(bytes: &[u8; 16]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join("")
}

fn send_key_chord(keys: &[VIRTUAL_KEY]) -> Result<()> {
    let mut inputs = Vec::with_capacity(keys.len() * 2);
    for &key in keys {
        inputs.push(key_input(key, KEYBD_EVENT_FLAGS(0)));
    }
    for &key in keys.iter().rev() {
        inputs.push(key_input(key, KEYEVENTF_KEYUP));
    }
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent == inputs.len() as u32 {
        Ok(())
    } else {
        bail!("SendInput sent {sent}/{} key events", inputs.len())
    }
}

fn key_input(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_reaches_bounds() {
        assert_eq!(interpolate_delta(13_200, 0, 36), 0);
        assert_eq!(interpolate_delta(13_200, 36, 36), 13_200);
        assert_eq!(interpolate_delta(-13_200, 36, 36), -13_200);
    }

    #[test]
    fn contact_frame_has_four_contacts() {
        let frame = native_contact_frame_with_origin(
            mouse5_win_core::native_touchpad::TOUCH_ORIGIN_X,
            100,
            true,
            7,
        );
        assert_eq!(frame.contacts.len(), 4);
        assert!(frame.contacts.iter().all(|contact| contact.tip));
        assert_eq!(frame.contacts[0].timestamp, 7);
    }

    #[test]
    fn agent_scale_matches_default_swipe_distance() {
        assert_eq!(raw_dx_to_touch_dx(DEFAULT_RAW_DISTANCE), 8_600);
        assert_eq!(raw_dx_to_touch_dx(10_000), MAX_LIVE_TOUCH_DELTA);
    }

    #[test]
    fn expected_desktop_tracks_windows_gesture_direction() {
        let state = desktop_state_at(1);
        assert_eq!(
            expected_index_text(&state, expected_desktop_after_delta(&state, -100)),
            "2"
        );
        assert_eq!(
            expected_index_text(&state, expected_desktop_after_delta(&state, 100)),
            "0"
        );
    }

    #[test]
    fn strict_probe_accepts_only_after_up_expected_desktop() {
        let before = desktop_state_at(1);
        let after = desktop_state_at(2);
        assert!(strict_probe_failure(
            "pipeline-probe",
            "case",
            "next_desktop",
            -100,
            &before,
            &after,
            true,
            ProbePhase::AfterUp,
            expected_desktop_after_delta(&before, -100),
        )
        .is_none());
    }

    #[test]
    fn strict_probe_rejects_during_down() {
        let before = desktop_state_at(1);
        let after = desktop_state_at(2);
        assert!(strict_probe_failure(
            "pipeline-probe",
            "case",
            "next_desktop",
            -100,
            &before,
            &after,
            true,
            ProbePhase::DuringDown,
            expected_desktop_after_delta(&before, -100),
        )
        .is_some());
    }

    #[test]
    fn strict_probe_rejects_wrong_or_missing_desktop_change() {
        let before = desktop_state_at(1);
        assert!(strict_probe_failure(
            "pipeline-probe",
            "wrong",
            "next_desktop",
            -100,
            &before,
            &desktop_state_at(0),
            true,
            ProbePhase::AfterUp,
            expected_desktop_after_delta(&before, -100),
        )
        .is_some());
        assert!(strict_probe_failure(
            "pipeline-probe",
            "none",
            "next_desktop",
            -100,
            &before,
            &before,
            false,
            ProbePhase::None,
            expected_desktop_after_delta(&before, -100),
        )
        .is_some());
    }

    fn desktop_state_at(index: usize) -> VirtualDesktopState {
        let desktops = [[0u8; 16], [1u8; 16], [2u8; 16]];
        VirtualDesktopState {
            current: desktops[index],
            desktops: desktops.to_vec(),
        }
    }
}
