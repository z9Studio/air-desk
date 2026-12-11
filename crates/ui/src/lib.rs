//! Pure GPUI presentation layer for Vexel: GPU remote canvas, session tabs, LAN peers, and address book.

rust_i18n::i18n!("../../assets/locales", fallback = "en");

pub mod assets;
pub mod command_palette;
pub mod device_art;
pub mod device_previews;
pub mod host_bridge;
pub mod i18n;
pub mod panels;
pub mod panels_book;
pub mod panels_cards;
pub mod panels_connect;
pub mod panels_files;
pub mod panels_files_actions;
pub mod panels_files_pane;
pub mod panels_header;
pub mod panels_lan;
pub mod panels_modals;
pub mod panels_settings;
pub mod panels_sidebar;
pub mod panels_transfers;
pub mod primitives;
pub mod remote_canvas;
pub mod remote_session;
pub mod session_actions;
pub mod session_chrome;
pub mod session_topbar;
pub mod session_types;
pub mod text_input;
pub mod theme;
pub mod workspace_connect;
pub mod workspace_render;
pub mod workspace_tasks;
pub mod workspace_view;

pub use assets::EmbeddedAssets;
pub use i18n::init_i18n;
pub use theme::apply_theme;
pub use workspace_view::WorkspaceView;
