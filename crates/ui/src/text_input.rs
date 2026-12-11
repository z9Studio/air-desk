use gpui::{
    ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, SharedString, Styled as _, Window, div,
    px,
};

use crate::theme::theme;

/// Events emitted by [`TextInput`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextInputEvent {
    Change,
    Submit,
}

/// Lightweight pure-GPUI single-line text input with paste, masking, and borderless mode.
pub struct TextInput {
    value: String,
    placeholder: SharedString,
    masked: bool,
    borderless: bool,
    focus_handle: FocusHandle,
}

impl TextInput {
    /// Creates a new empty [`TextInput`] with the given placeholder text.
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<'_, Self>) -> Self {
        Self {
            value: String::new(),
            placeholder: placeholder.into(),
            masked: false,
            borderless: false,
            focus_handle: cx.focus_handle(),
        }
    }

    /// Masks entered characters when displaying passwords.
    #[must_use]
    pub const fn masked(mut self) -> Self {
        self.masked = true;
        self
    }

    /// Removes outer frame border when embedded inside a pill search container.
    #[must_use]
    pub const fn borderless(mut self) -> Self {
        self.borderless = true;
        self
    }

    /// Returns the current text value.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
    }

    /// Replaces the current text value and notifies listeners.
    pub fn set_value(&mut self, next: impl Into<String>, cx: &mut Context<'_, Self>) {
        self.value = next.into();
        cx.emit(TextInputEvent::Change);
        cx.notify();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let cmd_or_ctrl = event.keystroke.modifiers.platform || event.keystroke.modifiers.control;

        if key == "enter" {
            cx.emit(TextInputEvent::Submit);
            return;
        }
        if cmd_or_ctrl && key == "v" {
            if let Some(item) = cx.read_from_clipboard()
                && let Some(text) = item.text()
            {
                let clean: String = text.chars().filter(|c| *c != '\r' && *c != '\n').collect();
                if !clean.is_empty() {
                    self.value.push_str(&clean);
                    cx.emit(TextInputEvent::Change);
                    cx.notify();
                }
            }
            return;
        }
        if cmd_or_ctrl && key == "c" && !self.masked && !self.value.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.value.clone()));
            return;
        }
        if key == "backspace" {
            if cmd_or_ctrl {
                self.value.clear();
            } else {
                self.value.pop();
            }
            cx.emit(TextInputEvent::Change);
            cx.notify();
            return;
        }
        if key == "escape" && !self.value.is_empty() {
            self.value.clear();
            cx.emit(TextInputEvent::Change);
            cx.notify();
            return;
        }
        if !cmd_or_ctrl
            && !event.keystroke.modifiers.alt
            && let Some(ch) = &event.keystroke.key_char
        {
            self.value.push_str(ch);
            cx.emit(TextInputEvent::Change);
            cx.notify();
        }
    }
}

impl EventEmitter<TextInputEvent> for TextInput {}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let colors = theme(cx);
        let focused = self.focus_handle.is_focused(window);
        let border_color = if focused {
            colors.accent
        } else {
            colors.border
        };
        let is_empty = self.value.is_empty();
        let display_text = if is_empty {
            self.placeholder.clone()
        } else {
            let shown = if self.masked {
                "•".repeat(self.value.chars().count())
            } else {
                self.value.clone()
            };
            if focused {
                SharedString::from(format!("{shown}|"))
            } else {
                SharedString::from(shown)
            }
        };
        let text_color = if is_empty {
            colors.muted_foreground
        } else {
            colors.foreground
        };

        let mut root = div()
            .track_focus(&self.focus_handle)
            .w_full()
            .px_2p5()
            .py_1p5()
            .text_sm()
            .text_color(text_color)
            .cursor_text()
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(display_text);
        if !self.borderless {
            root = root
                .min_h(px(34.0))
                .rounded_md()
                .border_1()
                .border_color(border_color)
                .bg(colors.surface);
        }
        root
    }
}
