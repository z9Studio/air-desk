use gpui::{
    Context, FontWeight, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use vexel_core::format_unix_timestamp;
use vexel_proto::FileEntry;

use crate::primitives::{ButtonVariant, button, icon_svg};
use crate::remote_session::RemoteSessionView;
use crate::theme::ThemeColors;
use crate::workspace_view::WorkspaceView;

/// Formats file byte counts cleanly for the Finder table (`18.5 MB`, `420 KB`, `—`).
#[must_use]
pub(crate) fn format_bytes(bytes: u64, is_dir: bool) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    if is_dir {
        return "—".to_owned();
    }
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Derives a concise Finder-like kind string from filename & directory flag.
#[must_use]
pub(crate) fn file_kind(name: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return "Folder";
    }
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "svg" => "Image",
        "mp4" | "mov" | "mkv" => "Video",
        "zip" | "tar" | "gz" | "7z" => "Archive",
        "pdf" => "PDF document",
        "rs" | "ts" | "tsx" | "py" | "toml" | "json" => "Source",
        _ => "Document",
    }
}

pub(crate) fn render_table_cols(colors: ThemeColors) -> gpui::Div {
    div()
        .px_2()
        .py_1()
        .border_b_1()
        .border_color(colors.border)
        .flex()
        .items_center()
        .gap_2()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.muted_foreground)
        .child(div().flex_1().min_w_0().child("Name"))
        .child(div().w(px(64.0)).child("Size"))
        .child(div().w(px(74.0)).child("Kind"))
        .child(div().w(px(88.0)).child("Date Modified"))
}

pub(crate) fn render_file_row(
    id: (&'static str, usize),
    entry: &FileEntry,
    selected: bool,
    colors: ThemeColors,
) -> gpui::Stateful<gpui::Div> {
    let icon_path = if entry.is_dir {
        "icons/folder.svg"
    } else {
        "icons/file.svg"
    };
    let icon_tint = if entry.is_dir {
        colors.accent
    } else {
        colors.muted_foreground
    };
    let bg = if selected {
        colors.muted_surface
    } else {
        colors.surface
    };
    let date_str = if entry.modified_epoch_secs > 0 {
        format_unix_timestamp(entry.modified_epoch_secs)
    } else {
        "—".to_owned()
    };

    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_md()
        .bg(bg)
        .cursor_pointer()
        .hover(move |s| s.bg(colors.surface_hover))
        .flex()
        .items_center()
        .gap_2()
        .text_xs()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap_1p5()
                .child(icon_svg(icon_path, 13.0, icon_tint))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(colors.foreground)
                        .child(entry.name.clone()),
                ),
        )
        .child(
            div()
                .w(px(64.0))
                .text_color(colors.muted_foreground)
                .child(format_bytes(entry.size_bytes, entry.is_dir)),
        )
        .child(
            div()
                .w(px(74.0))
                .text_color(colors.muted_foreground)
                .child(file_kind(&entry.name, entry.is_dir)),
        )
        .child(
            div()
                .w(px(88.0))
                .text_color(colors.muted_foreground)
                .child(date_str),
        )
}

pub(crate) fn pane_shell(
    title: String,
    path_str: String,
    up_id: &'static str,
    act_id: &'static str,
    act_icon: &'static str,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let is_local = up_id == "loc-up";
    let up_btn = button(up_id, "..", ButtonVariant::Ghost, false, colors).on_click(cx.listener(
        move |this, _, _, cx| {
            if is_local {
                this.local_up_dir(cx);
            } else if let Some(sess) = this.sessions.first().cloned() {
                sess.update(cx, RemoteSessionView::up_remote_dir);
            }
        },
    ));
    let act_btn = div()
        .id(act_id)
        .p_1p5()
        .rounded_md()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .cursor_pointer()
        .hover(move |s| s.bg(colors.surface_hover))
        .on_click(cx.listener(move |this, _, _, cx| {
            if is_local {
                if let Some(ref f) = this.selected_local_file.clone() {
                    this.send_local_file_to_active(f, cx);
                }
            } else if let Some(ref f) = this.selected_remote_file.clone() {
                this.download_remote_file_to_local(f, cx);
            }
        }))
        .child(icon_svg(act_icon, 13.0, colors.muted_foreground));

    let path_bar = div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px_2p5()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(colors.border)
                .bg(colors.background)
                .flex()
                .items_center()
                .gap_1p5()
                .child(icon_svg("icons/folder.svg", 13.0, colors.muted_foreground))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(colors.foreground)
                        .child(path_str),
                ),
        )
        .child(act_btn);

    div()
        .flex_1()
        .min_w_0()
        .p_3p5()
        .rounded_xl()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .shadow_xs()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.foreground)
                        .child(title),
                )
                .child(up_btn),
        )
        .child(path_bar)
        .child(render_table_cols(colors))
}

pub(crate) fn pane_footer(text: String) -> gpui::Div {
    div().pt_1().flex().justify_center().text_xs().child(text)
}
