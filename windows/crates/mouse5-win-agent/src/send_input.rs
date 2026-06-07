use anyhow::{anyhow, Result};
use mouse5_win_core::Direction;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LEFT, VK_LWIN, VK_RIGHT, VK_TAB,
};

pub fn toggle_task_view(open_guess: bool) -> Result<()> {
    if open_guess {
        send_key_sequence(&[VK_ESCAPE])
    } else {
        send_key_chord(&[VK_LWIN, VK_TAB])
    }
}

pub fn switch_desktop(direction: Direction) -> Result<()> {
    match direction {
        Direction::Left => send_key_chord(&[VK_CONTROL, VK_LWIN, VK_LEFT]),
        Direction::Right => send_key_chord(&[VK_CONTROL, VK_LWIN, VK_RIGHT]),
    }
}

pub fn send_key_chord(keys: &[VIRTUAL_KEY]) -> Result<()> {
    let mut inputs = Vec::with_capacity(keys.len() * 2);
    for &key in keys {
        inputs.push(key_input(key, KEYBD_EVENT_FLAGS(0)));
    }
    for &key in keys.iter().rev() {
        inputs.push(key_input(key, KEYEVENTF_KEYUP));
    }
    send_inputs(&inputs)
}

pub fn send_key_sequence(keys: &[VIRTUAL_KEY]) -> Result<()> {
    let mut inputs = Vec::with_capacity(keys.len() * 2);
    for &key in keys {
        inputs.push(key_input(key, KEYBD_EVENT_FLAGS(0)));
        inputs.push(key_input(key, KEYEVENTF_KEYUP));
    }
    send_inputs(&inputs)
}

fn send_inputs(inputs: &[INPUT]) -> Result<()> {
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent == inputs.len() as u32 {
        Ok(())
    } else {
        Err(anyhow!(
            "SendInput sent {sent}/{} events; UIPI or foreground integrity may have blocked injection",
            inputs.len()
        ))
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
