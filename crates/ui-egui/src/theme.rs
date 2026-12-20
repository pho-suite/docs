//! Semantic colours, spacing and the craft-theme root for the shell.
//!
//! Raw colours live only in this module; widgets and screens use the tokens returned here.

use std::sync::{Arc, LazyLock};

use egui::{Color32, Ui};
use pho_theme::{Appearance, Contrast, Mode, Rgba, SUITE_DEFAULT, Size, Srgba, TextSize, ThemeDef, Tokens as ThemeTokens, builtins, resolve};

/// Spacing steps for layout rhythm, in logical points.
pub(crate) mod spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const XL: f32 = 24.0;
}

/// Fixed shell sizes, in logical points.
pub(crate) mod size {
    pub const TOP_BAR: f32 = 40.0;
    pub const TAB_BAR: f32 = 32.0;
    pub const RIBBON: f32 = 172.0;
    pub const STATUS_BAR: f32 = 26.0;
    pub const RULER: f32 = 22.0;
    pub const NAV: f32 = 220.0;
    pub const CONTROL: f32 = 28.0;
}

/// Semantic colours used by the shell.
#[derive(Clone, Copy)]
pub(crate) struct Tokens {
    pub frame: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub separator: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub focus_ring: Color32,
}

impl Tokens {
    pub(crate) fn from_visuals(visuals: &egui::Visuals) -> Self {
        let theme = resolved(visuals.dark_mode);
        Self {
            frame: rgba(theme.color.surface.panel),
            surface: rgba(theme.color.surface.canvas),
            raised: rgba(theme.color.surface.raised),
            separator: rgba(theme.color.line.border),
            text_primary: rgba(theme.color.text.normal),
            text_secondary: rgba(theme.color.text.muted),
            accent: rgba(theme.color.accent.strong),
            focus_ring: rgba(theme.color.line.focus),
        }
    }
}

pub(crate) fn tokens(ui: &Ui) -> Tokens {
    Tokens::from_visuals(ui.visuals())
}

/// Tint that leaves bridge-rendered tile pixels unmodified.
pub(crate) const fn image_tint() -> Color32 {
    Color32::WHITE
}

fn rgba(value: Rgba) -> Color32 {
    Color32::from(Srgba::from(value))
}

/// The suite theme used by both the shell and craft-ui's own controls.
pub(crate) fn root_env(mode: Mode) -> pho_ui::runtime::env::RootEnv {
    static DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| {
        let theme = builtins().iter().find(|theme| theme.id.as_str() == SUITE_DEFAULT).unwrap_or(&builtins()[0]);
        Arc::new(theme.clone())
    });
    pho_ui::runtime::env::RootEnv::default().library_theme(DEF.clone()).mode(mode)
}

/// Applies the shell spacing and palette to both egui themes once at startup.
pub(crate) fn install(ctx: &egui::Context) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let mut style = (*ctx.style_of(theme)).clone();
        let tokens = Tokens::from_visuals(&style.visuals);
        style.spacing.item_spacing = egui::vec2(spacing::SM, spacing::XS);
        style.spacing.button_padding = egui::vec2(spacing::SM, spacing::XS);
        style.spacing.interact_size.y = size::CONTROL;
        style.visuals.panel_fill = tokens.frame;
        style.visuals.window_fill = tokens.raised;
        style.visuals.window_stroke = egui::Stroke::new(1.0, tokens.separator);
        style.visuals.weak_text_color = Some(tokens.text_secondary);
        style.visuals.widgets.noninteractive.fg_stroke.color = tokens.text_primary;
        style.visuals.selection.bg_fill = tokens.accent.gamma_multiply(0.35);
        style.visuals.selection.stroke = egui::Stroke::new(1.0, tokens.focus_ring);
        ctx.set_style_of(theme, style);
    }
}

fn resolved(dark: bool) -> &'static ThemeTokens {
    static DARK: LazyLock<ThemeTokens> = LazyLock::new(|| resolve_theme(Mode::Dark));
    static LIGHT: LazyLock<ThemeTokens> = LazyLock::new(|| resolve_theme(Mode::Light));
    if dark { &DARK } else { &LIGHT }
}

fn resolve_theme(mode: Mode) -> ThemeTokens {
    let theme = builtins().iter().find(|theme| theme.id.as_str() == SUITE_DEFAULT).unwrap_or(&builtins()[0]);
    let appearance = Appearance { mode, contrast: Contrast::Standard, size: Size::Compact, text_size: TextSize::Small, reduced_motion: true };
    resolve(theme, appearance, None).tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_resolve_in_both_modes() {
        for mode in [Mode::Light, Mode::Dark] {
            let theme = resolve_theme(mode);
            assert_ne!(theme.color.text.normal, theme.color.surface.panel);
        }
        let _ = root_env(Mode::Light);
    }
}
