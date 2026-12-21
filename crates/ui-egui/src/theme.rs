//! Semantic colours, spacing, typography, elevation and the craft-theme root for the shell.
//!
//! Raw colours live only in this module; widgets and screens use the tokens returned here.

use std::sync::{Arc, LazyLock};

use egui::{Color32, Ui};
use pho_theme::{Appearance, Contrast, Mode, Rgba, SUITE_DEFAULT, Size, Srgba, TextSize, ThemeDef, Tokens as ThemeTokens, builtins, resolve};

/// Spacing steps for layout rhythm, in logical points (4/8 base grid).
pub(crate) mod spacing {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
}

/// Corner radii, in logical points.
pub(crate) mod radius {
    pub const SM: f32 = 4.0;
    pub const LG: f32 = 8.0;
    pub const PAGE: f32 = 4.0;
}

/// Typography hierarchy (Inter Regular/SemiBold from craft-ui defaults).
pub(crate) mod font {
    pub const CAPTION: f32 = 11.0;
    pub const LABEL: f32 = 12.0;
    pub const BODY: f32 = 13.0;
    pub const TITLE: f32 = 14.0;
    pub const HEADING: f32 = 20.0;
}

/// Fixed shell sizes, in logical points.
pub(crate) mod size {
    pub const TOP_BAR: f32 = 40.0;
    pub const TAB_BAR: f32 = 34.0;
    pub const RIBBON: f32 = 112.0;
    pub const STATUS_BAR: f32 = 28.0;
    pub const RULER: f32 = 20.0;
    pub const NAV: f32 = 232.0;
    pub const CONTROL: f32 = 28.0;
    pub const PAGE_MARGIN: f32 = 28.0;
}

/// Semantic colours used by the shell.
#[derive(Clone, Copy)]
pub(crate) struct Tokens {
    pub frame: Color32,
    pub raised: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub focus_ring: Color32,
    pub chrome: Color32,
    pub workspace: Color32,
    pub page: Color32,
    pub page_shadow: Color32,
    pub divider: Color32,
    pub border: Color32,
    pub sunken: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub selected: Color32,
    pub accent_border: Color32,
    pub accent_text: Color32,
    pub shadow: Color32,
}

const PAGE_LIGHT: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
const PAGE_DARK: Color32 = Color32::from_rgb(0xf4, 0xf3, 0xef);
const PAGE_SHADOW_LIGHT: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 48);
const PAGE_SHADOW_DARK: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 132);

impl Tokens {
    pub(crate) fn from_visuals(visuals: &egui::Visuals) -> Self {
        let theme = resolved(visuals.dark_mode);
        let dark = visuals.dark_mode;
        Self {
            frame: rgba(theme.color.surface.panel),
            raised: rgba(theme.color.surface.raised),
            text_primary: rgba(theme.color.text.normal),
            text_secondary: rgba(theme.color.text.muted),
            accent: rgba(theme.color.accent.strong),
            focus_ring: rgba(theme.color.line.focus),
            chrome: rgba(theme.color.surface.chrome),
            workspace: rgba(theme.color.surface.canvas),
            page: if dark { PAGE_DARK } else { PAGE_LIGHT },
            page_shadow: if dark { PAGE_SHADOW_DARK } else { PAGE_SHADOW_LIGHT },
            divider: rgba(theme.color.line.divider),
            border: rgba(theme.color.line.border),
            sunken: rgba(theme.color.surface.sunken),
            hover: rgba(theme.color.state.hover),
            pressed: rgba(theme.color.state.pressed),
            selected: rgba(theme.color.state.selected),
            accent_border: rgba(theme.color.accent.border),
            accent_text: rgba(theme.color.accent.text),
            shadow: rgba(theme.color.surface.shadow),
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

/// Applies a persisted appearance preference (`None`/system, `light`, `dark`).
pub(crate) fn apply_preference(ctx: &egui::Context, preference: Option<&str>) {
    let theme = match preference {
        Some("light") => egui::ThemePreference::Light,
        Some("dark") => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    };
    ctx.set_theme(theme);
    ctx.request_repaint();
}

/// Applies the shell spacing and palette to both egui themes once at startup.
pub(crate) fn install(ctx: &egui::Context) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let mut style = (*ctx.style_of(theme)).clone();
        let tokens = Tokens::from_visuals(&style.visuals);
        let corner = egui::CornerRadius::same(radius::SM as u8);
        style.spacing.item_spacing = egui::vec2(spacing::SM, spacing::SM);
        style.spacing.button_padding = egui::vec2(spacing::MD, spacing::XS + 2.0);
        style.spacing.interact_size.y = size::CONTROL;
        style.spacing.scroll.bar_width = 10.0;
        style.visuals.panel_fill = tokens.frame;
        style.visuals.window_fill = tokens.raised;
        style.visuals.window_stroke = egui::Stroke::new(1.0, tokens.border);
        style.visuals.window_corner_radius = egui::CornerRadius::same(radius::LG as u8);
        style.visuals.menu_corner_radius = egui::CornerRadius::same(radius::LG as u8);
        style.visuals.extreme_bg_color = tokens.sunken;
        style.visuals.faint_bg_color = tokens.hover;
        style.visuals.hyperlink_color = tokens.accent_text;
        style.visuals.weak_text_color = Some(tokens.text_secondary);
        style.visuals.widgets.noninteractive.bg_fill = tokens.frame;
        style.visuals.widgets.noninteractive.weak_bg_fill = tokens.frame;
        style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, tokens.divider);
        style.visuals.widgets.noninteractive.fg_stroke.color = tokens.text_primary;
        style.visuals.widgets.noninteractive.corner_radius = corner;
        style.visuals.widgets.inactive.bg_fill = tokens.raised;
        style.visuals.widgets.inactive.weak_bg_fill = tokens.raised;
        style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, tokens.border);
        style.visuals.widgets.inactive.fg_stroke.color = tokens.text_primary;
        style.visuals.widgets.inactive.corner_radius = corner;
        style.visuals.widgets.hovered.bg_fill = tokens.hover;
        style.visuals.widgets.hovered.weak_bg_fill = tokens.hover;
        style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, tokens.accent_border);
        style.visuals.widgets.hovered.fg_stroke.color = tokens.text_primary;
        style.visuals.widgets.hovered.corner_radius = corner;
        style.visuals.widgets.active.bg_fill = tokens.pressed;
        style.visuals.widgets.active.weak_bg_fill = tokens.pressed;
        style.visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, tokens.accent);
        style.visuals.widgets.active.fg_stroke.color = tokens.text_primary;
        style.visuals.widgets.active.corner_radius = corner;
        style.visuals.widgets.open = style.visuals.widgets.hovered;
        style.visuals.selection.bg_fill = tokens.selected;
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
    // Keep the suite reduced-motion default until an OS/preference reduction signal is wired.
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

    fn luminance(color: Color32) -> f32 {
        let channel = |value: u8| {
            let c = f32::from(value) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        let (high, low) = if la > lb { (la, lb) } else { (lb, la) };
        (high + 0.05) / (low + 0.05)
    }

    #[test]
    fn semantic_tokens_meet_wcag_aa_text_contrast() {
        for dark in [false, true] {
            let visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
            let tokens = Tokens::from_visuals(&visuals);
            let on_accent = rgba(resolved(dark).color.text.on_accent);
            for (name, fg, bg) in [
                ("primary/frame", tokens.text_primary, tokens.frame),
                ("primary/raised", tokens.text_primary, tokens.raised),
                ("primary/workspace", tokens.text_primary, tokens.workspace),
                ("secondary/raised", tokens.text_secondary, tokens.raised),
                ("secondary/frame", tokens.text_secondary, tokens.frame),
                ("on_accent/accent", on_accent, tokens.accent),
                ("accent_text/raised", tokens.accent_text, tokens.raised),
            ] {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{name} contrast {ratio:.2} in dark={dark}");
            }
            assert!(contrast(tokens.page, tokens.workspace) > 1.0, "page must stand off the workspace");
            assert_ne!(tokens.page_shadow.a(), 0);
        }
    }
}
