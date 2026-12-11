use std::path::Path;

use gpui::{
    Context, IntoElement, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div,
};
use rust_i18n::t;
use vexel_proto::FileEntry;

use crate::panels_files_actions::{render_center_arrows, render_transfer_banner};
use crate::panels_files_pane::{pane_footer, pane_shell, render_file_row};
use crate::panels_transfers::render_transfers_card;
use crate::session_types::TransferItem;
use crate::theme::{ThemeColors, theme};
use crate::workspace_view::WorkspaceView;

/// Renders Image 1's dual-pane Local <-> Remote file manager and `Active Transfers` card.
pub fn render_shared_files_panel(
    device_name: &str,
    local_dir: &Path,
    local_entries: &[FileEntry],
    cx: &mut Context<'_, WorkspaceView>,
) -> impl IntoElement + use<> {
    let colors = theme(cx);
    let view = cx.entity().read(cx);
    let (sel_local, sel_remote) = (
        view.selected_local_file.clone(),
        view.selected_remote_file.clone(),
    );
    let remote_meta = view.sessions.first().map(|s| {
        let r = s.read(cx);
        (
            r.title.clone(),
            r.remote_path.clone(),
            r.remote_files.clone(),
            r.transfers.clone(),
        )
    });

    let top_banner = render_transfer_banner(
        device_name,
        remote_meta.as_ref().map(|m| m.0.as_str()),
        colors,
        cx,
    );
    let local_pane = render_local_pane(
        device_name,
        local_dir,
        local_entries,
        sel_local.as_deref(),
        colors,
        cx,
    );
    let (remote_title, remote_path, remote_entries, transfers): (
        _,
        _,
        Vec<FileEntry>,
        Vec<TransferItem>,
    ) = match remote_meta {
        Some((t, p, f, tr)) => (format!("{t} (Remote)"), p, f, tr),
        None => (
            "Remote Device (Disconnected)".to_owned(),
            "—".to_owned(),
            Vec::new(),
            Vec::new(),
        ),
    };
    let remote_pane = render_remote_pane(
        &remote_title,
        &remote_path,
        &remote_entries,
        sel_remote.as_deref(),
        colors,
        cx,
    );
    let center_arrows = render_center_arrows(sel_local, sel_remote, colors, cx);

    div()
        .flex()
        .flex_col()
        .gap_4()
        .w_full()
        .child(top_banner)
        .child(
            div()
                .flex()
                .items_start()
                .gap_3()
                .child(local_pane)
                .child(center_arrows)
                .child(remote_pane),
        )
        .child(render_transfers_card(&transfers, cx))
}

fn render_local_pane(
    device_name: &str,
    local_dir: &Path,
    entries: &[FileEntry],
    selected: Option<&str>,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let mut pane = pane_shell(
        format!("{device_name} (Local)"),
        local_dir.display().to_string(),
        "loc-up",
        "loc-act",
        "icons/upload.svg",
        colors,
        cx,
    );
    for (idx, entry) in entries.iter().take(40).enumerate() {
        let name = entry.name.clone();
        let is_dir = entry.is_dir;
        let is_sel = selected == Some(name.as_str());
        let row = render_file_row(("lf-row", idx), entry, is_sel, colors).on_click(cx.listener(
            move |this, _, _, cx| {
                if is_dir {
                    this.navigate_local_dir(&name, cx);
                } else {
                    this.selected_local_file = Some(name.clone());
                    cx.notify();
                }
            },
        ));
        pane = pane.child(row);
    }
    pane.child(pane_footer(format!("{} items", entries.len())).text_color(colors.muted_foreground))
}

fn render_remote_pane(
    title: &str,
    remote_path: &str,
    entries: &[FileEntry],
    selected: Option<&str>,
    colors: ThemeColors,
    cx: &mut Context<'_, WorkspaceView>,
) -> gpui::Div {
    let mut pane = pane_shell(
        title.to_owned(),
        remote_path.to_owned(),
        "rem-up",
        "rem-act",
        "icons/download.svg",
        colors,
        cx,
    );
    if entries.is_empty() {
        pane = pane.child(
            div()
                .py_8()
                .flex()
                .justify_center()
                .text_xs()
                .text_color(colors.muted_foreground)
                .child(t!("files.connect_hint").into_owned()),
        );
    } else {
        for (idx, entry) in entries.iter().take(40).enumerate() {
            let name = entry.name.clone();
            let is_dir = entry.is_dir;
            let is_sel = selected == Some(name.as_str());
            let row = render_file_row(("rf-row", idx), entry, is_sel, colors).on_click(
                cx.listener(move |this, _, _, cx| {
                    if let Some(sess) = this.sessions.first().cloned()
                        && is_dir
                    {
                        sess.update(cx, |s, cx| s.enter_remote_dir(&name, cx));
                    } else {
                        this.selected_remote_file = Some(name.clone());
                        cx.notify();
                    }
                }),
            );
            pane = pane.child(row);
        }
    }
    pane.child(pane_footer(format!("{} items", entries.len())).text_color(colors.muted_foreground))
}
