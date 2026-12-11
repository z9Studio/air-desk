use std::path::PathBuf;

use gpui::{
    Context, ExternalPaths, FontWeight, InteractiveElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use rust_i18n::t;
use vexel_media::list_directory;

use crate::primitives::{ButtonVariant, button, icon_svg};
use crate::remote_session::RemoteSessionView;
use crate::theme::ThemeColors;
use crate::workspace_view::{ActiveSection, WorkspaceView};

impl WorkspaceView {
    pub fn open_shared_files(&mut self, cx: &mut Context<'_, Self>) {
        if let ActiveSection::Session(idx) = self.section
            && let Some(sess) = self.sessions.get(idx).cloned()
        {
            sess.update(cx, RemoteSessionView::prompt_upload);
            return;
        }
        self.sync_shared_folders(cx);
        self.set_section(ActiveSection::SharedFiles, cx);
    }

    pub fn sync_shared_folders(&mut self, cx: &mut Context<'_, Self>) {
        self.local_files = list_directory(&self.local_dir).unwrap_or_default();
        if let Some(sess) = self.sessions.first().cloned() {
            sess.update(cx, RemoteSessionView::refresh_remote_dir);
        }
        cx.notify();
    }

    pub fn handle_external_drop(&mut self, paths: &ExternalPaths, cx: &mut Context<'_, Self>) {
        let active_idx = match self.section {
            ActiveSection::Session(i) => Some(i),
            _ => (!self.sessions.is_empty()).then_some(0),
        };
        if let Some(idx) = active_idx
            && let Some(sess) = self.sessions.get(idx).cloned()
        {
            let list = paths.paths().to_vec();
            sess.update(cx, move |s, cx| s.upload_paths(&list, cx));
            self.show_toast("Sending dropped file(s) to remote session".to_owned(), cx);
            return;
        }
        self.show_toast(
            "Connect to a remote computer first to AirDrop files".to_owned(),
            cx,
        );
    }

    pub fn navigate_local_dir(&mut self, name: &str, cx: &mut Context<'_, Self>) {
        let next = self.local_dir.join(name);
        if next.is_dir() {
            self.local_files = list_directory(&next).unwrap_or_default();
            self.local_dir = next;
            self.selected_local_file = None;
            cx.notify();
        }
    }

    pub fn local_up_dir(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(parent) = self.local_dir.parent().map(PathBuf::from) {
            self.local_files = list_directory(&parent).unwrap_or_default();
            self.local_dir = parent;
            self.selected_local_file = None;
            cx.notify();
        }
    }

    pub fn send_local_file_to_active(&mut self, file_name: &str, cx: &mut Context<'_, Self>) {
        let path = self.local_dir.join(file_name);
        if let Some(sess) = self.sessions.first().cloned() {
            sess.update(cx, move |s, cx| s.upload_paths(&[path], cx));
            self.show_toast(format!("AirDropping {file_name}"), cx);
        } else {
            self.show_toast("Open a remote session first to send files".to_owned(), cx);
        }
    }

    pub fn download_remote_file_to_local(&mut self, file_name: &str, cx: &mut Context<'_, Self>) {
        let dest_dir = self.local_dir.clone();
        if let Some(sess) = self.sessions.first().cloned() {
            let name = file_name.to_owned();
            sess.update(cx, move |s, cx| s.download_to_dir(&name, &dest_dir, cx));
            self.show_toast(
                format!("Downloading {file_name} -> {}", self.local_dir.display()),
                cx,
            );
        } else {
            self.show_toast(
                "Open a remote session first to download files".to_owned(),
                cx,
            );
        }
    }
}

pub(crate) fn render_transfer_banner(
    local_name: &str,
    remote_name: Option<&str>,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let label = match remote_name {
        Some(r) => format!("{local_name}  ↔  {r}"),
        None => format!("{local_name}  •  {}", t!("files.local_only")),
    };
    let dot_color = if remote_name.is_some() {
        colors.success
    } else {
        colors.muted_foreground
    };
    div()
        .px_4()
        .py_2p5()
        .rounded_xl()
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface)
        .shadow_xs()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(dot_color))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.foreground)
                        .child(label),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .id("sync-folder-btn")
                        .px_3()
                        .py_1()
                        .rounded_lg()
                        .border_1()
                        .border_color(colors.accent.opacity(0.4))
                        .bg(colors.surface)
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.accent)
                        .cursor_pointer()
                        .hover(move |s| s.bg(colors.surface_hover))
                        .on_click(cx.listener(|this, _, _, cx| this.sync_shared_folders(cx)))
                        .child(icon_svg("icons/refresh.svg", 12.0, colors.accent))
                        .child(t!("files.sync_folder").into_owned()),
                )
                .child(button(
                    "ft-more",
                    "•••",
                    ButtonVariant::Secondary,
                    false,
                    colors,
                )),
        )
}

pub(crate) fn render_center_arrows(
    sel_local: Option<String>,
    sel_remote: Option<String>,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let arrow_box = |id: &'static str, icon: &'static str| {
        div()
            .id(id)
            .w(px(30.0))
            .h(px(30.0))
            .rounded_lg()
            .border_1()
            .border_color(colors.border)
            .bg(colors.surface)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(colors.surface_hover))
            .child(icon_svg(icon, 14.0, colors.muted_foreground))
    };
    let push_btn = arrow_box("ft-push-arrow", "icons/arrow-right.svg").on_click(cx.listener(
        move |this, _, _, cx| {
            if let Some(ref f) = sel_local {
                this.send_local_file_to_active(f, cx);
            }
        },
    ));
    let pull_btn = arrow_box("ft-pull-arrow", "icons/arrow-left.svg").on_click(cx.listener(
        move |this, _, _, cx| {
            if let Some(ref f) = sel_remote {
                this.download_remote_file_to_local(f, cx);
            }
        },
    ));
    div()
        .flex()
        .flex_col()
        .justify_center()
        .gap_2()
        .child(push_btn)
        .child(pull_btn)
}
