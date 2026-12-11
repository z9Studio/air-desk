use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard as _, Mouse as _, Settings};
use vexel_core::CoreError;
use vexel_proto::{InputMsg, KeyCode, MouseButton};

/// Abstract remote input injector on the controlled host.
pub trait InputInjector: Send {
    fn inject(
        &mut self,
        msg: &InputMsg,
        origin_x: i32,
        origin_y: i32,
        width: u32,
        height: u32,
    ) -> Result<(), CoreError>;
}

/// Cross-platform mouse & keyboard injector powered by `enigo`.
pub struct EnigoInjector {
    enigo: Enigo,
}

impl EnigoInjector {
    /// Initializes an `enigo` input context.
    pub fn new() -> Result<Self, CoreError> {
        let enigo = Enigo::new(&Settings::default())
            .map_err(|err| CoreError::Media(format!("failed to init input injector: {err}")))?;
        Ok(Self { enigo })
    }
}

impl InputInjector for EnigoInjector {
    #[allow(clippy::cast_possible_truncation)]
    fn inject(
        &mut self,
        msg: &InputMsg,
        origin_x: i32,
        origin_y: i32,
        width: u32,
        height: u32,
    ) -> Result<(), CoreError> {
        match msg {
            InputMsg::MouseMove { nx, ny } => {
                let x = origin_x + ((nx.clamp(0.0, 1.0)) * width as f32).round() as i32;
                let y = origin_y + ((ny.clamp(0.0, 1.0)) * height as f32).round() as i32;
                self.enigo
                    .move_mouse(x, y, Coordinate::Abs)
                    .map_err(|err| CoreError::Media(err.to_string()))?;
            }
            InputMsg::MouseButton { button, down } => {
                let btn = match button {
                    MouseButton::Left => Button::Left,
                    MouseButton::Right => Button::Right,
                    MouseButton::Middle => Button::Middle,
                };
                let dir = if *down {
                    Direction::Press
                } else {
                    Direction::Release
                };
                self.enigo
                    .button(btn, dir)
                    .map_err(|err| CoreError::Media(err.to_string()))?;
            }
            InputMsg::MouseWheel { dx, dy } => {
                if dy.abs() > 0.01 {
                    self.enigo
                        .scroll((*dy).round() as i32, Axis::Vertical)
                        .map_err(|err| CoreError::Media(err.to_string()))?;
                }
                if dx.abs() > 0.01 {
                    self.enigo
                        .scroll((*dx).round() as i32, Axis::Horizontal)
                        .map_err(|err| CoreError::Media(err.to_string()))?;
                }
            }
            InputMsg::Key { code, down } => {
                let dir = if *down {
                    Direction::Press
                } else {
                    Direction::Release
                };
                if let Some(key) = map_key(code) {
                    self.enigo
                        .key(key, dir)
                        .map_err(|err| CoreError::Media(err.to_string()))?;
                } else if *down && let KeyCode::Character(text) = code {
                    self.enigo
                        .text(text)
                        .map_err(|err| CoreError::Media(err.to_string()))?;
                }
            }
            InputMsg::ReleaseAll => {
                for key in [Key::Control, Key::Alt, Key::Shift, Key::Meta] {
                    let _ = self.enigo.key(key, Direction::Release);
                }
            }
        }
        Ok(())
    }
}

/// No-op input injector used in loopback demo mode or tests so cursor doesn't hijack itself.
#[derive(Debug, Default)]
pub struct NoopInjector;

impl InputInjector for NoopInjector {
    fn inject(&mut self, _: &InputMsg, _: i32, _: i32, _: u32, _: u32) -> Result<(), CoreError> {
        Ok(())
    }
}

fn map_key(code: &KeyCode) -> Option<Key> {
    match code {
        KeyCode::Character(s) => {
            let mut chars = s.chars();
            let ch = chars.next()?;
            if chars.next().is_none() {
                Some(Key::Unicode(ch))
            } else {
                None
            }
        }
        KeyCode::Enter => Some(Key::Return),
        KeyCode::Backspace => Some(Key::Backspace),
        KeyCode::Tab => Some(Key::Tab),
        KeyCode::Escape => Some(Key::Escape),
        KeyCode::Space => Some(Key::Space),
        KeyCode::Left => Some(Key::LeftArrow),
        KeyCode::Right => Some(Key::RightArrow),
        KeyCode::Up => Some(Key::UpArrow),
        KeyCode::Down => Some(Key::DownArrow),
        KeyCode::Home => Some(Key::Home),
        KeyCode::End => Some(Key::End),
        KeyCode::PageUp => Some(Key::PageUp),
        KeyCode::PageDown => Some(Key::PageDown),
        KeyCode::Delete => Some(Key::Delete),
        KeyCode::Control => Some(Key::Control),
        KeyCode::Alt => Some(Key::Alt),
        KeyCode::Shift => Some(Key::Shift),
        KeyCode::Meta => Some(Key::Meta),
    }
}
