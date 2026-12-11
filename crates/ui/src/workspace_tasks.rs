use std::time::Duration;

use gpui::{AppContext as _, ClipboardItem, Context, Entity};
use rust_i18n::t;
use vexel_core::{CoreError, NewPeer, VexelConfig, fuzzy_filter};
use vexel_net::LanDiscovery;
use vexel_proto::NodeIdentity;

use crate::text_input::TextInput;
use crate::workspace_view::WorkspaceView;

/// Form inputs backing the `+ Add Computer` modal.
pub struct AddPeerInputs {
    pub peer_id: Entity<TextInput>,
    pub alias: Entity<TextInput>,
    pub endpoint: Entity<TextInput>,
    pub mac_addr: Entity<TextInput>,
}

impl WorkspaceView {
    pub fn copy_peer_id(&mut self, cx: &mut Context<'_, Self>) {
        let id = self.identity.peer_id().as_str().to_owned();
        self.copy_text(&id, cx);
    }

    pub fn copy_text(&mut self, text: &str, cx: &mut Context<'_, Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        self.show_toast(format!("Copied: {text}"), cx);
    }

    pub fn toggle_connect_options(&mut self, cx: &mut Context<'_, Self>) {
        self.show_connect_options = !self.show_connect_options;
        cx.notify();
    }

    pub(crate) fn schedule_debounced_config_save(&mut self, cx: &mut Context<'_, Self>) {
        self.bounds_save_seq = self.bounds_save_seq.wrapping_add(1);
        let seq = self.bounds_save_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
            let _ = this.update(cx, |view, _| {
                if view.bounds_save_seq == seq {
                    view.save_config_async();
                }
            });
        })
        .detach();
    }

    pub fn toggle_pin(&mut self, id: i64, cx: &mut Context<'_, Self>) {
        let db = self.db.clone();
        self.spawn_db_task(
            cx,
            move || db.toggle_pin(id),
            |view, updated, cx| {
                if let Some(p) = view.peers.iter_mut().find(|x| x.id == updated.id) {
                    *p = updated;
                }
                view.recompute_filter();
                cx.notify();
            },
        );
    }

    pub fn delete_peer(&mut self, id: i64, cx: &mut Context<'_, Self>) {
        let db = self.db.clone();
        self.spawn_db_task(
            cx,
            move || db.delete_peer(id),
            move |view, (), cx| {
                view.peers.retain(|x| x.id != id);
                view.recompute_filter();
                cx.notify();
            },
        );
    }
    pub(crate) fn save_peer_async(
        &mut self,
        peer_id: &str,
        alias: &str,
        endpoint: &str,
        cx: &mut Context<'_, Self>,
    ) {
        let Ok(new_peer) = NewPeer::try_new(peer_id, alias, endpoint) else {
            return;
        };
        let db = self.db.clone();
        self.spawn_db_task(
            cx,
            move || db.upsert_peer(&new_peer),
            |view, saved, cx| {
                if let Some(existing) = view.peers.iter_mut().find(|p| p.peer_id == saved.peer_id) {
                    *existing = saved;
                } else {
                    view.peers.insert(0, saved);
                }
                view.recompute_filter();
                cx.notify();
            },
        );
    }

    pub(crate) fn refresh_peers(&mut self, cx: &mut Context<'_, Self>) {
        let db = self.db.clone();
        self.spawn_db_task(
            cx,
            move || db.list_peers(),
            |view, peers, cx| {
                view.peers = peers;
                view.recompute_filter();
                cx.notify();
            },
        );
    }

    pub(crate) fn recompute_filter(&mut self) {
        self.filtered_peers = fuzzy_filter(&self.peers, &self.search_query, |p| &p.alias)
            .into_iter()
            .cloned()
            .collect();
    }

    pub(crate) fn show_toast(&mut self, message: String, cx: &mut Context<'_, Self>) {
        self.toast = Some(message);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update(cx, |view, cx| {
                view.toast = None;
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn save_config_async(&self) {
        let store = self.config_store.clone();
        let cfg = self.config.clone();
        self.runtime.spawn_blocking(move || {
            let _ = store.save(&cfg);
        });
    }

    pub(crate) fn spawn_db_task<T, F, H>(&self, cx: &mut Context<'_, Self>, work: F, on_ok: H)
    where
        T: Send + 'static,
        F: FnOnce() -> Result<T, CoreError> + Send + 'static,
        H: FnOnce(&mut Self, T, &mut Context<'_, Self>) + 'static,
    {
        let (tx, rx) = async_channel::bounded(1);
        self.runtime.spawn_blocking(move || {
            let _ = tx.send_blocking(work());
        });

        cx.spawn(async move |this, cx| match rx.recv().await {
            Ok(Ok(val)) => {
                let _ = this.update(cx, |view, cx| on_ok(view, val, cx));
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |view, cx| view.show_toast(err.to_string(), cx));
            }
            Err(_) => {}
        })
        .detach();
    }
}

pub(crate) fn spawn_lan_discovery(
    identity: &NodeIdentity,
    device_name: &str,
    listen_port: u16,
    cx: &mut Context<'_, WorkspaceView>,
) -> Option<LanDiscovery> {
    let (lan_tx, lan_rx) = async_channel::bounded::<()>(8);
    let lan = LanDiscovery::start(
        identity.peer_id().clone(),
        device_name,
        listen_port,
        move || {
            let _ = lan_tx.try_send(());
        },
    )
    .ok();
    cx.spawn(async move |this, cx| {
        while lan_rx.recv().await.is_ok() {
            if this
                .update(cx, |view, cx| {
                    if let Some(ref disc) = view.lan {
                        view.lan_peers = disc.peers();
                        cx.notify();
                    }
                })
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
    lan
}

pub(crate) type InputTuple = (
    Entity<TextInput>,
    Entity<TextInput>,
    Entity<TextInput>,
    Entity<TextInput>,
    Entity<TextInput>,
    Entity<TextInput>,
);

pub(crate) fn init_inputs(config: &VexelConfig, cx: &mut Context<'_, WorkspaceView>) -> InputTuple {
    let target = cx.new(|cx| {
        TextInput::new(t!("connect.remote_target_placeholder").into_owned(), cx).borderless()
    });
    let pw =
        cx.new(|cx| TextInput::new(t!("connect.password_placeholder").into_owned(), cx).masked());
    let alias = cx.new(|cx| TextInput::new(t!("connect.alias_placeholder").into_owned(), cx));
    let search =
        cx.new(|cx| TextInput::new(t!("address_book.search_placeholder").into_owned(), cx));
    let relay = cx.new(|cx| {
        let mut input = TextInput::new("127.0.0.1:4243", cx);
        if !config.relay_addr.is_empty() {
            input.set_value(config.relay_addr.clone(), cx);
        }
        input
    });
    let settings_pw =
        cx.new(|cx| TextInput::new(t!("settings.password_placeholder").into_owned(), cx).masked());
    (target, pw, alias, search, relay, settings_pw)
}

pub(crate) fn init_add_inputs(cx: &mut Context<'_, WorkspaceView>) -> AddPeerInputs {
    AddPeerInputs {
        peer_id: cx.new(|cx| TextInput::new("VX-XXXX-XXXX", cx)),
        alias: cx.new(|cx| TextInput::new("Studio Mac / Windows PC", cx)),
        endpoint: cx.new(|cx| TextInput::new(t!("connect.endpoint_placeholder").into_owned(), cx)),
        mac_addr: cx.new(|cx| TextInput::new(t!("connect.mac_placeholder").into_owned(), cx)),
    }
}
