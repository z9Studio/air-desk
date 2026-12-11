use gpui::{
    App, Background, Global, Hsla, WindowAppearance, linear_color_stop, linear_gradient, rgb,
};
use vexel_core::ThemePreference;

/// Semantic color palette for `AirDesk`'s pure-GPUI interface.
#[derive(Debug, Clone, Copy)]
pub struct ThemeColors {
    pub background: Hsla,
    pub sidebar_top: Hsla,
    pub sidebar_bottom: Hsla,
    pub surface: Hsla,
    pub muted_surface: Hsla,
    pub surface_hover: Hsla,
    pub border: Hsla,
    pub foreground: Hsla,
    pub muted_foreground: Hsla,
    pub accent: Hsla,
    pub accent_foreground: Hsla,
    pub success: Hsla,
    pub success_bg: Hsla,
    pub success_fg: Hsla,
    pub danger: Hsla,
}

impl ThemeColors {
    /// Crisp `AirDesk` Light palette matching native macOS frosted workspace styling.
    #[must_use]
    pub fn light() -> Self {
        Self {
            background: rgb(0x00F7_F9FC).into(),
            sidebar_top: rgb(0x00F1_F5FA).into(),
            sidebar_bottom: rgb(0x00DE_E8F5).into(),
            surface: rgb(0x00FF_FFFF).into(),
            muted_surface: rgb(0x00EB_EEF4).into(),
            surface_hover: rgb(0x00E3_E9F2).into(),
            border: rgb(0x00E3_E8F0).into(),
            foreground: rgb(0x000F_172A).into(),
            muted_foreground: rgb(0x0064_748B).into(),
            accent: rgb(0x000B_7EFF).into(),
            accent_foreground: rgb(0x00FF_FFFF).into(),
            success: rgb(0x0022_C55E).into(),
            success_bg: rgb(0x00E6_F7EC).into(),
            success_fg: rgb(0x0016_803C).into(),
            danger: rgb(0x00EF_4444).into(),
        }
    }

    /// `AirDesk` Dark palette.
    #[must_use]
    pub fn dark() -> Self {
        Self {
            background: rgb(0x000B_0F17).into(),
            sidebar_top: rgb(0x0011_1827).into(),
            sidebar_bottom: rgb(0x000F_172A).into(),
            surface: rgb(0x0016_1F2E).into(),
            muted_surface: rgb(0x001E_293B).into(),
            surface_hover: rgb(0x0025_3247).into(),
            border: rgb(0x0029_3548).into(),
            foreground: rgb(0x00F8_FAFC).into(),
            muted_foreground: rgb(0x0094_A3B8).into(),
            accent: rgb(0x000A_84FF).into(),
            accent_foreground: rgb(0x00FF_FFFF).into(),
            success: rgb(0x0022_C55E).into(),
            success_bg: rgb(0x0014_532D).into(),
            success_fg: rgb(0x0086_EFAC).into(),
            danger: rgb(0x00F8_7171).into(),
        }
    }

    /// Vertical gradient backdrop for the frosted left sidebar.
    #[must_use]
    pub fn sidebar_bg(self) -> Background {
        linear_gradient(
            180.0,
            linear_color_stop(self.sidebar_top, 0.0),
            linear_color_stop(self.sidebar_bottom, 1.0),
        )
    }
}

/// Global GPUI theme state.
#[derive(Debug, Clone, Copy)]
pub struct AppTheme {
    pub colors: ThemeColors,
}

impl Global for AppTheme {}

/// Returns the active theme colors from GPUI global state.
#[must_use]
pub fn theme(cx: &App) -> ThemeColors {
    cx.try_global::<AppTheme>()
        .map_or_else(ThemeColors::light, |t| t.colors)
}

/// Applies the user's [`ThemePreference`] to the global GPUI theme.
pub fn apply_theme(pref: ThemePreference, cx: &mut App) {
    let colors = match pref {
        ThemePreference::Light => ThemeColors::light(),
        ThemePreference::Dark => ThemeColors::dark(),
        ThemePreference::System => match cx.window_appearance() {
            WindowAppearance::Light | WindowAppearance::VibrantLight => ThemeColors::light(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeColors::dark(),
        },
    };
    cx.set_global(AppTheme { colors });
}

/// Cycles between Light and Dark theme preferences.
#[must_use]
pub fn next_theme_preference(current: ThemePreference) -> ThemePreference {
    match current {
        ThemePreference::Light => ThemePreference::Dark,
        ThemePreference::Dark | ThemePreference::System => ThemePreference::Light,
    }
}
