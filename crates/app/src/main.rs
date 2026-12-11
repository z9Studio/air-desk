#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod panic_hook;
mod tray;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context as _;
use gpui::{
    AppContext as _, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, px,
    size,
};
use vexel_core::VexelConfig;
use vexel_infra::{AsyncRuntime, ConfigStore, Database, init_logging};
use vexel_media::{EnigoInjector, NoopInjector, SyntheticCapturer, XcapCapturer};
use vexel_net::{HostConfig, HostServer};
use vexel_proto::{generate_pin, hash_password, random_bytes};
use vexel_ui::{EmbeddedAssets, WorkspaceView, apply_theme, init_i18n};

use crate::tray::{SystemTray, TrayAction};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

const APP_ID: &str = "airdesk";

fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_ID)
}

fn run() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--relay") {
        let bind: SocketAddr = args
            .get(2)
            .map_or("0.0.0.0:4243", String::as_str)
            .parse()
            .context("invalid relay bind address")?;
        let runtime = AsyncRuntime::new()?;
        return runtime
            .handle()
            .block_on(vexel_relay::run_relay_server(bind));
    }

    let base_data = data_dir();
    let log_dir = base_data.join("logs");
    let _log_guard = init_logging(&log_dir).context("failed to initialize logging")?;
    panic_hook::install_panic_hook(log_dir);

    let config_store = ConfigStore::new(ConfigStore::default_config_path(APP_ID));
    let mut config = config_store.load().unwrap_or_else(|err| {
        tracing::warn!(%err, "failed to load config; using defaults");
        VexelConfig::default()
    });
    init_i18n(&config.locale);

    let runtime = AsyncRuntime::new().context("failed to start async runtime")?;
    if args.get(1).map(String::as_str) == Some("--host") {
        return run_headless_host(&config_store, &mut config, &runtime);
    }

    let db = Database::open(&base_data.join("vexel.db")).context("failed to open sqlite db")?;
    run_gui(config, config_store, db, runtime);
    Ok(())
}

fn run_headless_host(
    config_store: &ConfigStore,
    config: &mut VexelConfig,
    runtime: &AsyncRuntime,
) -> anyhow::Result<()> {
    let identity = config_store.ensure_identity(config)?;
    let listen_addr: SocketAddr = format!("0.0.0.0:{}", config.listen_port).parse()?;
    let file_root = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let (salt, hash) = if let Some(pair) = config_store.resolve_access_password(config) {
        pair
    } else {
        let pin = generate_pin()?;
        let s = random_bytes::<16>()?;
        let h = hash_password(&pin, &s);
        tracing::info!(
            %pin,
            "headless host generated temporary access PIN (set persistent password in config/settings)"
        );
        (s, h)
    };
    let host = HostServer::start(
        HostConfig {
            identity,
            display_name: config.device_name.clone(),
            listen_addr,
            target_fps: config.target_fps,
            password_salt: Some(salt),
            password_hash: Some(hash),
            allow_keyboard_mouse: config.allow_keyboard_mouse,
            allow_clipboard: config.allow_clipboard,
            allow_audio: config.allow_audio,
            file_root,
            capturer_factory: Arc::new(|| match XcapCapturer::primary() {
                Ok(c) => Ok(Box::new(c)),
                Err(_) => Ok(Box::new(SyntheticCapturer::new(1280, 720))),
            }),
            injector_factory: Arc::new(|| match EnigoInjector::new() {
                Ok(i) => Ok(Box::new(i)),
                Err(_) => Ok(Box::new(NoopInjector)),
            }),
        },
        &runtime.handle(),
    )?;
    tracing::info!(addr = %host.local_addr(), "Vexel headless host running");
    runtime.handle().block_on(std::future::pending::<()>());
    Ok(())
}

fn run_gui(config: VexelConfig, config_store: ConfigStore, db: Database, runtime: AsyncRuntime) {
    let initial_theme = config.theme;
    let initial_window = config.window.clamped();

    Application::new()
        .with_assets(EmbeddedAssets)
        .run(move |cx| {
            apply_theme(initial_theme, cx);
            let bounds = Bounds::centered(
                None,
                size(px(initial_window.width), px(initial_window.height)),
                cx,
            );
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("AirDesk".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(16.0), px(18.0))),
                }),
                ..WindowOptions::default()
            };

            let mut view_entity = None;
            if let Err(err) = cx.open_window(options, |window, cx| {
                let entity = cx.new(|cx| {
                    WorkspaceView::new(
                        config.clone(),
                        config_store.clone(),
                        db.clone(),
                        runtime.clone(),
                        window,
                        cx,
                    )
                });
                view_entity = Some(entity.clone());
                entity
            }) {
                tracing::error!(?err, "failed to open main window");
            }

            if let Ok((tray, tray_rx)) = SystemTray::new() {
                cx.spawn(async move |cx| {
                    let _tray = tray;
                    while let Ok(action) = tray_rx.recv().await {
                        match action {
                            TrayAction::ShowWindow => {
                                let _ = cx.update(|cx| cx.activate(true));
                            }
                            TrayAction::ToggleTheme => {
                                if let Some(ref view) = view_entity {
                                    let _ = view.update(cx, WorkspaceView::toggle_theme);
                                }
                            }
                            TrayAction::Quit => {
                                let _ = cx.update(|cx| cx.quit());
                                break;
                            }
                        }
                    }
                })
                .detach();
            }
        });
}

fn main() {
    if let Err(err) = run() {
        tracing::error!(?err, "fatal startup error");
        std::process::exit(1);
    }
}
