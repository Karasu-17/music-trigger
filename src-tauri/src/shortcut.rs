//! 全局停止快捷键：GetAsyncKeyState 轮询方案。
//! 不用 RegisterHotKey（global-hotkey crate）的原因：LoL 的 Vanguard 反作弊会
//! 干扰对局内全局热键分发——实测游戏外正常、游戏内失效；轮询键态不受影响。
//! 快捷键每轮从配置实时读取，改键即时生效。

use crate::AppState;
use std::time::Duration;
use tauri::{Emitter, Manager};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

const POLL_MS: u64 = 50;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const VK_LWIN: i32 = 0x5B;
const VK_RWIN: i32 = 0x5C;

fn pressed(vk: i32) -> bool {
    unsafe { GetAsyncKeyState(vk) as u16 & 0x8000 != 0 }
}

/// 键名 → 虚拟键码（兼容 KeyX/DigitX/Backquote 代码写法与单字符写法）
fn vk_of(key: &str) -> Option<i32> {
    let mut k = key.trim().to_uppercase();
    if let Some(rest) = k.strip_prefix("KEY") {
        if rest.len() == 1 {
            k = rest.to_string();
        }
    }
    if let Some(rest) = k.strip_prefix("DIGIT") {
        if rest.len() == 1 {
            k = rest.to_string();
        }
    }
    Some(match k.as_str() {
        "`" | "~" | "BACKQUOTE" => 0xC0,
        "SPACE" => 0x20,
        "ENTER" => 0x0D,
        "TAB" => 0x09,
        "BACKSPACE" => 0x08,
        "DELETE" | "DEL" => 0x2E,
        "INSERT" | "INS" => 0x2D,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" => 0x21,
        "PAGEDOWN" => 0x22,
        "UP" => 0x26,
        "DOWN" => 0x28,
        "LEFT" => 0x25,
        "RIGHT" => 0x27,
        "CAPSLOCK" => 0x14,
        "PAUSE" => 0x13,
        "-" | "MINUS" => 0xBD,
        "=" | "EQUAL" => 0xBB,
        "[" | "BRACKETLEFT" => 0xDB,
        "]" | "BRACKETRIGHT" => 0xDD,
        "\\" | "BACKSLASH" => 0xDC,
        ";" | "SEMICOLON" => 0xBA,
        "'" | "QUOTE" => 0xDE,
        "," | "COMMA" => 0xBC,
        "." | "PERIOD" => 0xBE,
        "/" | "SLASH" => 0xBF,
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_digit() => {
            0x30 + (s.as_bytes()[0] - b'0') as i32
        }
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic() => {
            0x41 + (s.as_bytes()[0] - b'A') as i32
        }
        s if s.len() >= 2
            && s.starts_with('F')
            && s[1..].parse::<u32>().map(|n| (1..=12).contains(&n)).unwrap_or(false) =>
        {
            0x70 + (s[1..].parse::<i32>().unwrap() - 1)
        }
        _ => return None,
    })
}

fn modifier_vk(name: &str) -> Option<i32> {
    Some(match name.to_uppercase().as_str() {
        "CTRL" | "CONTROL" => VK_CONTROL,
        "ALT" => VK_MENU,
        "SHIFT" => VK_SHIFT,
        "SUPER" | "WIN" | "CMD" => VK_LWIN,
        _ => return None,
    })
}

/// "Ctrl+Alt+`" → (修饰键列表, 主键 VK)；必须带修饰键
fn parse_spec(spec: &str) -> Option<(Vec<i32>, i32)> {
    let parts: Vec<&str> = spec.split('+').map(|s| s.trim()).collect();
    if parts.len() < 2 {
        return None;
    }
    let vk = vk_of(parts.last()?)?;
    let mods: Vec<i32> = parts[..parts.len() - 1]
        .iter()
        .filter_map(|m| modifier_vk(m))
        .collect();
    if mods.is_empty() {
        return None;
    }
    Some((mods, vk))
}

/// 启动快捷键轮询线程（app 兼容阻塞线程，长驻轮询放 blocking 池）
pub fn spawn_stop_shortcut(app: tauri::AppHandle) {
    tauri::async_runtime::spawn_blocking(move || {
        let mut prev_down = false;
        loop {
            std::thread::sleep(Duration::from_millis(POLL_MS));
            let spec = app
                .state::<AppState>()
                .config
                .read()
                .unwrap()
                .stop_shortcut
                .clone();
            let Some((mods, vk)) = parse_spec(&spec) else {
                prev_down = false;
                continue;
            };
            let mods_ok = mods.iter().all(|m| {
                pressed(*m) || (*m == VK_LWIN && (pressed(VK_LWIN) || pressed(VK_RWIN)))
            });
            let down = mods_ok && pressed(vk);
            if down && !prev_down {
                let _ = app.emit("card-stop", ());
            }
            prev_down = down;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_alt_backquote() {
        assert_eq!(parse_spec("Alt+`"), Some((vec![VK_MENU], 0xC0)));
    }

    #[test]
    fn parse_ctrl_alt_backquote() {
        assert_eq!(parse_spec("Ctrl+Alt+`"), Some((vec![VK_CONTROL, VK_MENU], 0xC0)));
    }

    #[test]
    fn parse_requires_modifier() {
        assert_eq!(parse_spec("`"), None);
    }
}

