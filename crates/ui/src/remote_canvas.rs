use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    Bounds, Corners, InteractiveElement as _, IntoElement, KeyDownEvent, KeyUpEvent,
    MouseButton as GpuiMouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement as _, Pixels, Point, RenderImage, ScrollWheelEvent, Styled as _, canvas, div,
    point, px, rgb, size,
};
use image::{Frame, ImageBuffer};
use parking_lot::Mutex;
use smallvec::SmallVec;
use vexel_net::ClientHandle;
use vexel_proto::{InputMsg, KeyCode, MouseButton};

/// Wraps raw BGRA pixels into a GPU-uploadable GPUI [`RenderImage`].
#[must_use]
pub fn build_render_image(width: u32, height: u32, bgra: Vec<u8>) -> Option<Arc<RenderImage>> {
    let buffer = ImageBuffer::from_raw(width, height, bgra)?;
    let frames = SmallVec::from_elem(Frame::new(buffer), 1);
    Some(Arc::new(RenderImage::new(frames)))
}

/// Computes aspect-preserving letterboxed bounds inside `container`.
#[must_use]
pub fn compute_letterbox_bounds(
    container: Bounds<Pixels>,
    frame_w: u32,
    frame_h: u32,
) -> Bounds<Pixels> {
    if frame_w == 0 || frame_h == 0 {
        return container;
    }
    let cw = f32::from(container.size.width).max(1.0);
    let ch = f32::from(container.size.height).max(1.0);
    let fw = frame_w as f32;
    let fh = frame_h as f32;
    let scale = (cw / fw).min(ch / fh);
    let rw = fw * scale;
    let rh = fh * scale;
    let ox = f32::from(container.origin.x) + (cw - rw) * 0.5;
    let oy = f32::from(container.origin.y) + (ch - rh) * 0.5;
    Bounds::new(point(px(ox), px(oy)), size(px(rw), px(rh)))
}

/// Converts a window point into normalized `[0.0, 1.0]` remote screen coordinates.
#[must_use]
pub fn normalize_pointer(pos: Point<Pixels>, fit: Bounds<Pixels>) -> Option<(f32, f32)> {
    let fw = f32::from(fit.size.width);
    let fh = f32::from(fit.size.height);
    if fw <= 1.0 || fh <= 1.0 {
        return None;
    }
    let nx = (f32::from(pos.x) - f32::from(fit.origin.x)) / fw;
    let ny = (f32::from(pos.y) - f32::from(fit.origin.y)) / fh;
    if (0.0..=1.0).contains(&nx) && (0.0..=1.0).contains(&ny) {
        Some((nx, ny))
    } else {
        None
    }
}

/// Renders the GPU-accelerated remote screen canvas and captures mouse/keyboard input.
pub fn render_remote_canvas<S: std::hash::BuildHasher + Send + Sync + 'static>(
    image: Option<Arc<RenderImage>>,
    stale_images: Vec<Arc<RenderImage>>,
    frame_size: (u32, u32),
    last_bounds: &Arc<Mutex<Bounds<Pixels>>>,
    pressed_keys: &Arc<Mutex<HashMap<String, KeyCode, S>>>,
    client: Option<&ClientHandle>,
) -> impl IntoElement {
    let bounds_for_paint = Arc::clone(last_bounds);
    let canvas_el = canvas(
        move |bounds, _window, _cx| {
            let fit = compute_letterbox_bounds(bounds, frame_size.0, frame_size.1);
            *bounds_for_paint.lock() = fit;
            fit
        },
        move |_bounds, fit, window, _cx| {
            for old in stale_images {
                let _ = window.drop_image(old);
            }
            if let Some(img) = image {
                let _ = window.paint_image(fit, Corners::default(), img, 0, false);
            }
        },
    )
    .size_full();

    let bounds_move = Arc::clone(last_bounds);
    let pressed_down = Arc::clone(pressed_keys);
    let pressed_up = Arc::clone(pressed_keys);
    let c_move = client.cloned();
    let c_wheel = client.cloned();
    let key_down_client = client.cloned();
    let key_up_client = client.cloned();

    let root =
        div()
            .size_full()
            .bg(rgb(0x0000_0000))
            .on_mouse_move(move |evt: &MouseMoveEvent, _, _| {
                if let Some(ref handle) = c_move
                    && let Some((nx, ny)) = normalize_pointer(evt.position, *bounds_move.lock())
                {
                    handle.send_input(InputMsg::MouseMove { nx, ny });
                }
            });
    let root = bind_mouse_btn(root, GpuiMouseButton::Left, MouseButton::Left, client);
    let root = bind_mouse_btn(root, GpuiMouseButton::Right, MouseButton::Right, client);
    let root = bind_mouse_btn(root, GpuiMouseButton::Middle, MouseButton::Middle, client);

    root.on_scroll_wheel(move |evt: &ScrollWheelEvent, _, _| {
        if let Some(ref handle) = c_wheel {
            let delta = evt.delta.pixel_delta(px(16.0));
            handle.send_input(InputMsg::MouseWheel {
                dx: f32::from(delta.x) / 24.0,
                dy: f32::from(delta.y) / 24.0,
            });
        }
    })
    .on_key_down(move |evt: &KeyDownEvent, _, _| {
        if let Some(ref handle) = key_down_client
            && let Some(code) = map_gpui_key(evt)
        {
            pressed_down
                .lock()
                .insert(evt.keystroke.key.clone(), code.clone());
            handle.send_input(InputMsg::Key { code, down: true });
        }
    })
    .on_key_up(move |evt: &KeyUpEvent, _, _| {
        if let Some(ref handle) = key_up_client
            && let Some(code) = pressed_up
                .lock()
                .remove(&evt.keystroke.key)
                .or_else(|| map_gpui_key_up(evt))
        {
            handle.send_input(InputMsg::Key { code, down: false });
        }
    })
    .child(canvas_el)
}

fn bind_mouse_btn(
    el: gpui::Div,
    gpui_btn: GpuiMouseButton,
    btn: MouseButton,
    client: Option<&ClientHandle>,
) -> gpui::Div {
    let down_handle = client.cloned();
    let up_handle = client.cloned();
    el.on_mouse_down(gpui_btn, move |_: &MouseDownEvent, _, _| {
        if let Some(ref handle) = down_handle {
            handle.send_input(InputMsg::MouseButton {
                button: btn,
                down: true,
            });
        }
    })
    .on_mouse_up(gpui_btn, move |_: &MouseUpEvent, _, _| {
        if let Some(ref handle) = up_handle {
            handle.send_input(InputMsg::MouseButton {
                button: btn,
                down: false,
            });
        }
    })
}

fn map_gpui_key(evt: &KeyDownEvent) -> Option<KeyCode> {
    map_key_name(
        evt.keystroke.key.as_str(),
        evt.keystroke.key_char.as_deref(),
    )
}

fn map_gpui_key_up(evt: &KeyUpEvent) -> Option<KeyCode> {
    map_key_name(
        evt.keystroke.key.as_str(),
        evt.keystroke.key_char.as_deref(),
    )
}

fn map_key_name(key: &str, key_char: Option<&str>) -> Option<KeyCode> {
    match key {
        "enter" => Some(KeyCode::Enter),
        "backspace" => Some(KeyCode::Backspace),
        "tab" => Some(KeyCode::Tab),
        "escape" => Some(KeyCode::Escape),
        "space" => Some(KeyCode::Space),
        "left" => Some(KeyCode::Left),
        "right" => Some(KeyCode::Right),
        "up" => Some(KeyCode::Up),
        "down" => Some(KeyCode::Down),
        "home" => Some(KeyCode::Home),
        "end" => Some(KeyCode::End),
        "pageup" => Some(KeyCode::PageUp),
        "pagedown" => Some(KeyCode::PageDown),
        "delete" => Some(KeyCode::Delete),
        "control" => Some(KeyCode::Control),
        "alt" => Some(KeyCode::Alt),
        "shift" => Some(KeyCode::Shift),
        "platform" | "meta" | "super" => Some(KeyCode::Meta),
        _ => key_char
            .filter(|s| !s.is_empty())
            .map(|s| KeyCode::Character(s.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_letterbox_preserves_aspect_ratio() {
        let container = Bounds::new(point(px(0.0), px(0.0)), size(px(1000.0), px(1000.0)));
        let fit = compute_letterbox_bounds(container, 1600, 800);
        assert!((f32::from(fit.size.width) - 1000.0).abs() < 0.5);
        assert!((f32::from(fit.size.height) - 500.0).abs() < 0.5);
        assert!((f32::from(fit.origin.y) - 250.0).abs() < 0.5);
    }
}
