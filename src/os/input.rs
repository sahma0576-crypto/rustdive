use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use serde::Deserialize;
use std::thread;
use std::time::Duration;

#[derive(Debug, Deserialize, Clone)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum AgentAction {
    Click { x: i32, y: i32 },
    DoubleClick { x: i32, y: i32 },
    RightClick { x: i32, y: i32 },
    TypeText { text: String },
    PressKey { key: String },
    Scroll { dy: i32 },
    Wait { ms: u64 },
    Done { summary: String },
}

pub fn execute_action(action: &AgentAction, screen_w: u32, screen_h: u32) -> Result<String, String> {
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| format!("Enigo init: {e:?}"))?;

    let to_px = |nx: i32, ny: i32| -> (i32, i32) {
        let px = ((nx.clamp(0, 1000) as f64 / 1000.0) * screen_w as f64) as i32;
        let py = ((ny.clamp(0, 1000) as f64 / 1000.0) * screen_h as f64) as i32;
        (px, py)
    };

    match action {
        AgentAction::Click { x, y } => {
            let (px, py) = to_px(*x, *y);
            enigo.move_mouse(px, py, Coordinate::Abs).map_err(|e| format!("{e:?}"))?;
            thread::sleep(Duration::from_millis(60));
            enigo.button(Button::Left, Direction::Click).map_err(|e| format!("{e:?}"))?;
            Ok(format!("Clicked ({px}, {py})"))
        }
        AgentAction::DoubleClick { x, y } => {
            let (px, py) = to_px(*x, *y);
            enigo.move_mouse(px, py, Coordinate::Abs).map_err(|e| format!("{e:?}"))?;
            thread::sleep(Duration::from_millis(60));
            enigo.button(Button::Left, Direction::Click).map_err(|e| format!("{e:?}"))?;
            thread::sleep(Duration::from_millis(40));
            enigo.button(Button::Left, Direction::Click).map_err(|e| format!("{e:?}"))?;
            Ok(format!("Double-clicked ({px}, {py})"))
        }
        AgentAction::RightClick { x, y } => {
            let (px, py) = to_px(*x, *y);
            enigo.move_mouse(px, py, Coordinate::Abs).map_err(|e| format!("{e:?}"))?;
            thread::sleep(Duration::from_millis(60));
            enigo.button(Button::Right, Direction::Click).map_err(|e| format!("{e:?}"))?;
            Ok(format!("Right-clicked ({px}, {py})"))
        }
        AgentAction::TypeText { text } => {
            enigo.text(text).map_err(|e| format!("{e:?}"))?;
            Ok(format!("Typed: {text}"))
        }
        AgentAction::PressKey { key } => {
            let k = match key.to_lowercase().as_str() {
                "enter" | "return" => Key::Return,
                "escape" | "esc" => Key::Escape,
                "tab" => Key::Tab,
                "backspace" => Key::Backspace,
                "space" => Key::Space,
                "win" | "super" | "meta" => Key::Meta,
                "up" => Key::UpArrow,
                "down" => Key::DownArrow,
                "left" => Key::LeftArrow,
                "right" => Key::RightArrow,
                other if other.len() == 1 => Key::Unicode(other.chars().next().unwrap()),
                _ => Key::Return,
            };
            enigo.key(k, Direction::Click).map_err(|e| format!("{e:?}"))?;
            Ok(format!("Pressed {key}"))
        }
        AgentAction::Scroll { dy } => {
            enigo.scroll(*dy, Axis::Vertical).map_err(|e| format!("{e:?}"))?;
            Ok(format!("Scrolled {dy}"))
        }
        AgentAction::Wait { ms } => {
            thread::sleep(Duration::from_millis((*ms).min(5000)));
            Ok(format!("Waited {ms}ms"))
        }
        AgentAction::Done { summary } => Ok(format!("Done: {summary}")),
    }
}
