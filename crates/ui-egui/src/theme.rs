//! Semantic colours, Office theme palettes, spacing, typography and craft-theme roots for the shell.
//!
//! Raw colours live only in this module; widgets and screens use the tokens returned here.

use std::sync::{Arc, LazyLock};

use egui::{Color32, Ui};
use pho_theme::{ColorToken, Mode, Rgba, SUITE_DEFAULT, ThemeDef, builtins};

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
    pub const RIBBON: f32 = 6.0;
    pub const TITLE_SEARCH: f32 = 3.0;
}

/// Typography hierarchy (Inter Regular/SemiBold from craft-ui defaults).
pub(crate) mod font {
    pub const CAPTION: f32 = 11.0;
    pub const LABEL: f32 = 12.0;
    pub const TITLE: f32 = 14.0;
    pub const HEADING: f32 = 20.0;
}

/// Fixed shell sizes, in logical points.
pub(crate) mod size {
    pub const TOP_BAR: f32 = 40.0;
    pub const TAB_BAR: f32 = 39.0;
    pub const RIBBON: f32 = 98.0;
    pub const STATUS_BAR: f32 = 22.0;
    pub const RULER: f32 = 20.0;
    pub const NAV: f32 = 270.0;
    pub const NAV_WIDE: f32 = 350.0;
    pub const BACKSTAGE_NAV: f32 = 160.0;
    pub const BACKSTAGE_ROW: f32 = 40.0;
    pub const BACKSTAGE_BACK: f32 = 48.0;
    pub const START_NAV: f32 = 66.0;
    pub const TEMPLATE_CARD_WIDTH: f32 = 126.0;
    pub const TEMPLATE_CARD_WIDE: f32 = 180.0;
    pub const DASHBOARD_CONTENT_MAX: f32 = 1604.0;
    pub const TEMPLATE_CARD_HEIGHT: f32 = 150.0;
    pub const TEMPLATE_SLOT_MAX: f32 = 204.0;
    pub const CONTROL: f32 = 28.0;
    pub const PAGE_MARGIN_X: f32 = 28.0;
    /// The Word 100% reference has an 18-point gap before its one-pixel paper edge.
    pub const PAGE_MARGIN_Y: f32 = 19.0;
    pub const CANVAS_SCROLL_THUMB: f32 = 9.0;
    pub const CANVAS_SCROLL_GUTTER: f32 = 4.0;
}

/// Office appearance choices. `System` follows the OS light/dark mode (White or Black).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ThemeChoice {
    #[default]
    System,
    White,
    DarkGray,
    Black,
    Colorful,
}

impl ThemeChoice {
    pub(crate) fn from_preference(value: Option<&str>) -> Self {
        match value {
            Some("white") | Some("light") => Self::White,
            Some("dark-gray") => Self::DarkGray,
            Some("black") | Some("dark") => Self::Black,
            Some("colorful") => Self::Colorful,
            _ => Self::System,
        }
    }
}

/// Canonical persisted theme value (`system` or one of the four Office themes), with legacy
/// `light`/`dark` accepted and normalized for existing preferences.
pub(crate) fn canonical_theme_preference(value: &str) -> Option<Option<&'static str>> {
    match value {
        "system" => Some(None),
        "white" | "light" => Some(Some("white")),
        "dark-gray" => Some(Some("dark-gray")),
        "black" | "dark" => Some(Some("black")),
        "colorful" => Some(Some("colorful")),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ThemeState {
    choice: ThemeChoice,
    never_change_page_color: bool,
}

fn state_id() -> egui::Id {
    egui::Id::unique("pho-docs-theme-state")
}

fn stored_state(ctx: &egui::Context) -> ThemeState {
    ctx.data(|data| data.get_temp::<ThemeState>(state_id())).unwrap_or(ThemeState { choice: ThemeChoice::System, never_change_page_color: true })
}

pub(crate) fn active_theme(ctx: &egui::Context) -> ThemeChoice {
    stored_state(ctx).choice
}

/// RGB swatch for a text/highlight palette value (raw colour construction stays in theme.rs).
pub(crate) fn palette_color(value: i64) -> egui::Color32 {
    let value = value.max(0) as u32;
    egui::Color32::from_rgb(((value >> 16) & 0xff) as u8, ((value >> 8) & 0xff) as u8, (value & 0xff) as u8)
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
    pub titlebar: Color32,
    pub title_search_border: Color32,
    pub ribbon: Color32,
    pub ribbon_card_border: Color32,
    pub status: Color32,
    pub status_separator: Color32,
    pub ribbon_accent: Color32,
    pub workspace: Color32,
    pub workspace_pane: Color32,
    pub page: Color32,
    pub page_border: Color32,
    pub canvas_scroll_track: Color32,
    pub canvas_scroll_thumb: Color32,
    pub canvas_scroll_hover: Color32,
    pub divider: Color32,
    pub border: Color32,
    /// Interactive table matrix cells need a stronger edge than decorative dividers.
    pub table_grid_border: Color32,
    /// Dimension preview edge, distinct from the keyboard focus ring.
    pub table_grid_preview: Color32,
    /// Settings-local inset, neutral outline/focus and disabled ink.
    pub options_inset: Color32,
    pub options_edge: Color32,
    pub options_focus: Color32,
    pub options_disabled_ink: Color32,
    pub sunken: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub selected: Color32,
    // Neutral selected inline ribbon/status controls, separate from dashboard cards.
    pub ribbon_inline_selected: Color32,
    pub ribbon_inline_edge: Color32,
    // Dashboard cards only: neutral selection independent of ribbon roles.
    pub dashboard_selected: Color32,
    pub dashboard_edge: Color32,
    pub accent_border: Color32,
    pub accent_text: Color32,
    pub on_accent: Color32,
    pub shadow: Color32,
    pub page_recolor: bool,
}

const WHITE_PAPER: Color32 = Color32::from_rgb(0xff, 0xff, 0xff);
const TRANSPARENT: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 0);

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(((hex >> 16) & 0xff) as u8, ((hex >> 8) & 0xff) as u8, (hex & 0xff) as u8)
}

/// Native Focus is deliberately dark independent of the shell theme; page
/// colour remains the existing document/theme preference. Measured Word-focus
/// strip and separator, with explicit neutral and destructive caption states.
pub(crate) struct FocusTokens {
    pub workspace: Color32,
    pub strip: Color32,
    pub separator: Color32,
    pub hover: Color32,
    pub pressed: Color32,
    pub close_hover: Color32,
    pub close_pressed: Color32,
    pub focus_ring: Color32,
    pub scroll_thumb: Color32,
    pub scroll_hover: Color32,
}

pub(crate) const FOCUS: FocusTokens = FocusTokens {
    workspace: rgb(0x000000),
    strip: rgb(0x0A0A0A),
    separator: rgb(0x666666),
    hover: rgb(0x252525),
    pressed: rgb(0x3A3A3A),
    close_hover: rgb(0xC42B1C),
    close_pressed: rgb(0xA0141E),
    focus_ring: rgb(0xDCDCDC),
    scroll_thumb: rgb(0x3C3C3C),
    scroll_hover: rgb(0x787878),
};

/// Office White (light): clean white ribbon/pages on soft grey chrome with the Office blue accent.
const WHITE: Tokens = Tokens {
    frame: rgb(0xF0F0F0),
    raised: rgb(0xFFFFFF),
    text_primary: rgb(0x1B1B1B),
    text_secondary: rgb(0x5A5A5A),
    accent: rgb(0x185ABD),
    focus_ring: rgb(0x185ABD),
    chrome: rgb(0xF0F0F0),
    titlebar: rgb(0xF0F0F0),
    title_search_border: rgb(0xD6D6D6),
    ribbon: rgb(0xFFFFFF),
    ribbon_card_border: rgb(0xD2D2D2),
    status: rgb(0xF5F5F5),
    status_separator: rgb(0xFFFFFF),
    ribbon_accent: TRANSPARENT,
    workspace: rgb(0xF0F0F0),
    workspace_pane: rgb(0xF5F5F5),
    page: WHITE_PAPER,
    page_border: rgb(0xC6C6C6),
    canvas_scroll_track: rgb(0xF5F5F5),
    canvas_scroll_thumb: rgb(0x707070),
    canvas_scroll_hover: rgb(0x545454),
    divider: rgb(0xE0E0E0),
    border: rgb(0xD1D1D1),
    table_grid_border: rgb(0x707070),
    table_grid_preview: rgb(0xC95A00),
    options_inset: rgb(0xEFEFEF),
    options_edge: rgb(0x838383),
    options_focus: rgb(0x1B1B1B),
    options_disabled_ink: rgb(0x777777),
    sunken: rgb(0xFAFAFA),
    hover: rgb(0xE8E8E8),
    pressed: rgb(0xDDDDDD),
    selected: rgb(0xD7E8F7),
    ribbon_inline_selected: rgb(0xEBEBEB),
    ribbon_inline_edge: rgb(0x616161),
    dashboard_selected: rgb(0xEBEBEB),
    dashboard_edge: rgb(0x616161),
    accent_border: rgb(0xB5D5F0),
    accent_text: rgb(0x185ABD),
    on_accent: rgb(0xFFFFFF),
    shadow: rgb(0x000000),
    page_recolor: false,
};

/// Office Dark Gray: mid-dark grey chrome, white sheet copy, blue accent.
const DARK_GRAY: Tokens = Tokens {
    frame: rgb(0x2B2B2B),
    raised: rgb(0x3B3B3B),
    text_primary: rgb(0xF5F5F5),
    text_secondary: rgb(0xD4D4D4),
    accent: rgb(0x0F6CBD),
    focus_ring: rgb(0x6CC4FF),
    chrome: rgb(0x333333),
    titlebar: rgb(0x313131),
    title_search_border: rgb(0x4C4C4C),
    ribbon: rgb(0x343434),
    ribbon_card_border: rgb(0x4C4C4C),
    status: rgb(0x2B2B2B),
    status_separator: rgb(0x404040),
    ribbon_accent: TRANSPARENT,
    workspace: rgb(0x202020),
    workspace_pane: rgb(0x2B2B2B),
    page: rgb(0x2C2C2C),
    page_border: rgb(0x777777),
    canvas_scroll_track: rgb(0x303030),
    canvas_scroll_thumb: rgb(0x999999),
    canvas_scroll_hover: rgb(0xBABABA),
    divider: rgb(0x404040),
    border: rgb(0x4C4C4C),
    table_grid_border: rgb(0x979797),
    table_grid_preview: rgb(0xFF9147),
    options_inset: rgb(0x2C2C2C),
    options_edge: rgb(0x858585),
    options_focus: rgb(0xF5F5F5),
    options_disabled_ink: rgb(0xA0A0A0),
    sunken: rgb(0x252525),
    hover: rgb(0x494949),
    pressed: rgb(0x555555),
    selected: rgb(0x264A66),
    ribbon_inline_selected: rgb(0x4A4A4A),
    ribbon_inline_edge: rgb(0xB0B0B0),
    dashboard_selected: rgb(0x4A4A4A),
    dashboard_edge: rgb(0xB0B0B0),
    accent_border: rgb(0x2B6A9E),
    accent_text: rgb(0x6CC4FF),
    on_accent: rgb(0xFFFFFF),
    shadow: rgb(0x000000),
    page_recolor: true,
};

/// Office Black: near-black chrome and page, light type, blue accent.
const BLACK: Tokens = Tokens {
    frame: rgb(0x0A0A0A),
    raised: rgb(0x292929),
    text_primary: rgb(0xF2F2F2),
    text_secondary: rgb(0xC8C8C8),
    accent: rgb(0x2F6FD6),
    focus_ring: rgb(0x6CC4FF),
    chrome: rgb(0x0A0A0A),
    titlebar: rgb(0x0A0A0A),
    title_search_border: rgb(0x757575),
    ribbon: rgb(0x292929),
    ribbon_card_border: rgb(0x363636),
    status: rgb(0x141414),
    status_separator: rgb(0x3B3A39),
    ribbon_accent: TRANSPARENT,
    workspace: rgb(0x0A0A0A),
    workspace_pane: rgb(0x181818),
    page: rgb(0x1C1C1C),
    page_border: rgb(0x8C8C8C),
    canvas_scroll_track: rgb(0x141414),
    canvas_scroll_thumb: rgb(0x999999),
    canvas_scroll_hover: rgb(0xBABABA),
    divider: rgb(0x303030),
    border: rgb(0x3A3A3A),
    table_grid_border: rgb(0x8C8C8C),
    table_grid_preview: rgb(0xFF9147),
    options_inset: rgb(0x202020),
    options_edge: rgb(0x777777),
    options_focus: rgb(0xF2F2F2),
    options_disabled_ink: rgb(0x9B9B9B),
    sunken: rgb(0x1F1F1F),
    hover: rgb(0x333333),
    pressed: rgb(0x3F3F3F),
    selected: rgb(0x273B57),
    ribbon_inline_selected: rgb(0x383838),
    ribbon_inline_edge: rgb(0xADADAD),
    dashboard_selected: rgb(0x383838),
    dashboard_edge: rgb(0xADADAD),
    accent_border: rgb(0x2B5F8A),
    accent_text: rgb(0x8AB4F8),
    on_accent: rgb(0xFFFFFF),
    shadow: rgb(0x000000),
    page_recolor: true,
};

/// Office Colorful: White surfaces with the primary accent band on ribbon/header.
const COLORFUL: Tokens =
    Tokens { ribbon_accent: rgb(0x0F6CBD), ribbon: rgb(0xF2F8FD), titlebar: rgb(0xF7F7F7), status_separator: rgb(0xE0E0E0), ..WHITE };

impl Tokens {
    pub(crate) fn from_theme(choice: ThemeChoice, never_change_page_color: bool, system_dark: bool) -> Self {
        let effective = match choice {
            ThemeChoice::System => {
                if system_dark {
                    ThemeChoice::Black
                } else {
                    ThemeChoice::White
                }
            }
            other => other,
        };
        let mut tokens = match effective {
            ThemeChoice::White | ThemeChoice::System => WHITE,
            ThemeChoice::DarkGray => DARK_GRAY,
            ThemeChoice::Black => BLACK,
            ThemeChoice::Colorful => COLORFUL,
        };
        if never_change_page_color {
            tokens.page = WHITE_PAPER;
            tokens.page_recolor = false;
        }
        tokens
    }
}

pub(crate) fn tokens(ui: &Ui) -> Tokens {
    let state = stored_state(ui.ctx());
    if ui.ctx().data(|data| data.get_temp::<bool>(dialog_theme_id()).unwrap_or(false)) {
        dialog_tokens()
    } else {
        Tokens::from_theme(state.choice, state.never_change_page_color, ui.visuals().dark_mode)
    }
}

fn dialog_theme_id() -> egui::Id {
    egui::Id::unique("pho-docs-word-dialog-theme")
}

pub(crate) fn begin_dialog_theme(ctx: &egui::Context) -> Option<bool> {
    let id = dialog_theme_id();
    let previous = ctx.data(|data| data.get_temp::<bool>(id));
    ctx.data_mut(|data| data.insert_temp(id, true));
    previous
}

pub(crate) fn end_dialog_theme(ctx: &egui::Context, previous: Option<bool>) {
    let id = dialog_theme_id();
    ctx.data_mut(|data| {
        if let Some(previous) = previous {
            data.insert_temp(id, previous);
        } else {
            data.remove::<bool>(id);
        }
    });
}

pub(crate) fn dialog_tokens() -> Tokens {
    Tokens::from_theme(ThemeChoice::White, true, false)
}

/// Craft-ui theme used by native-style modal surfaces regardless of the editor's dark mode.
pub(crate) fn dialog_theme() -> Arc<ThemeDef> {
    Arc::clone(built_def(ThemeChoice::White))
}

/// Tint that leaves bridge-rendered tile pixels unmodified (page recolor transforms tiles explicitly).
pub(crate) const fn image_tint() -> Color32 {
    Color32::WHITE
}

fn from_color(color: Color32) -> Rgba {
    Rgba([color.r(), color.g(), color.b(), color.a()])
}

fn pin(pins: &mut pho_theme::Pins, path: &str, color: Color32) {
    if let Some(token) = ColorToken::from_path(path) {
        pins.colors.insert(token, from_color(color));
    }
}

fn theme_def(light: Tokens, dark: Tokens) -> ThemeDef {
    let mut def = builtins().iter().find(|theme| theme.id.as_str() == SUITE_DEFAULT).unwrap_or(&builtins()[0]).clone();
    def.pins.light.colors.clear();
    def.pins.dark.colors.clear();
    for (pins, t) in [(&mut def.pins.light, light), (&mut def.pins.dark, dark)] {
        for (path, color) in [
            ("surface.background", t.frame),
            ("surface.panel", t.raised),
            ("surface.canvas", t.workspace),
            ("surface.chrome", t.chrome),
            ("surface.raised", t.raised),
            ("surface.sunken", t.sunken),
            ("surface.shadow", t.shadow),
            ("text.normal", t.text_primary),
            ("text.muted", t.text_secondary),
            ("text.faint", t.text_secondary),
            ("line.divider", t.divider),
            ("line.border", t.border),
            ("line.control_edge", t.border),
            ("line.focus", t.focus_ring),
            ("state.hover", t.hover),
            ("state.pressed", t.pressed),
            ("state.selected", t.selected),
            ("accent.solid", t.accent),
            ("accent.strong", t.accent),
            ("accent.soft", t.selected),
            ("accent.border", t.accent_border),
            ("accent.text", t.accent_text),
            ("accent.on_soft", t.text_primary),
            ("text.on_accent", t.on_accent),
            ("text.on_strong", t.on_accent),
            ("text.on_selected", t.text_primary),
        ] {
            pin(pins, path, color);
        }
    }
    def
}

fn built_def(choice: ThemeChoice) -> &'static Arc<ThemeDef> {
    static SYSTEM: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| Arc::new(theme_def(WHITE, BLACK)));
    static WHITE_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| Arc::new(theme_def(WHITE, WHITE)));
    static DARK_GRAY_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| Arc::new(theme_def(DARK_GRAY, DARK_GRAY)));
    static BLACK_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| Arc::new(theme_def(BLACK, BLACK)));
    static COLORFUL_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| Arc::new(theme_def(COLORFUL, COLORFUL)));
    match choice {
        ThemeChoice::System => &SYSTEM,
        ThemeChoice::White => &WHITE_DEF,
        ThemeChoice::DarkGray => &DARK_GRAY_DEF,
        ThemeChoice::Black => &BLACK_DEF,
        ThemeChoice::Colorful => &COLORFUL_DEF,
    }
}

/// Scope the rectangular Word notice button role to actual Alerts; the pinned
/// Craft Alert API owns its alert-dialog, default action and focus semantics.
fn rectangular_button_def(choice: ThemeChoice, radius: f32) -> Arc<ThemeDef> {
    let mut def = (**built_def(choice)).clone();
    let shape = def.shape.get_or_insert(pho_theme::ShapeSeed {
        radius: None,
        radius_offset: None,
        button_radius: None,
        edge: None,
        knob: None,
        wells: None,
        grip: None,
        locator: None,
    });
    shape.button_radius = Some(radius);
    Arc::new(def)
}

pub(crate) fn notice_theme(choice: ThemeChoice) -> Arc<ThemeDef> {
    static SYSTEM: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::System, 3.0));
    static WHITE: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::White, 3.0));
    static DARK: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::DarkGray, 3.0));
    static BLACK: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::Black, 3.0));
    static COLORFUL: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::Colorful, 3.0));
    Arc::clone(match choice {
        ThemeChoice::System => &SYSTEM,
        ThemeChoice::White => &WHITE,
        ThemeChoice::DarkGray => &DARK,
        ThemeChoice::Black => &BLACK,
        ThemeChoice::Colorful => &COLORFUL,
    })
}

/// Only the measured desktop ribbon button scopes opt into the 2pt radius.
pub(crate) fn ribbon_button_theme(choice: ThemeChoice) -> Arc<ThemeDef> {
    static SYSTEM: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::System, 2.0));
    static WHITE: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::White, 2.0));
    static DARK: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::DarkGray, 2.0));
    static BLACK: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::Black, 2.0));
    static COLORFUL: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| rectangular_button_def(ThemeChoice::Colorful, 2.0));
    Arc::clone(match choice {
        ThemeChoice::System => &SYSTEM,
        ThemeChoice::White => &WHITE,
        ThemeChoice::DarkGray => &DARK,
        ThemeChoice::Black => &BLACK,
        ThemeChoice::Colorful => &COLORFUL,
    })
}

// Only actual Home inline IconButton leaves use this measured control
// radius and neutral on plate. The normal theme's accent and other surfaces
// remain unchanged; the toolkit still owns its true selected/access state.
fn ribbon_inline_def(choice: ThemeChoice, light: Tokens, dark: Tokens) -> Arc<ThemeDef> {
    let mut def = (*rectangular_button_def(choice, 2.0)).clone();
    for (pins, t) in [(&mut def.pins.light, light), (&mut def.pins.dark, dark)] {
        pin(pins, "accent.soft", t.ribbon_inline_selected);
        pin(pins, "accent.border", t.ribbon_inline_edge);
        pin(pins, "accent.on_soft", t.text_primary);
    }
    if let Some(shape) = &mut def.shape {
        let mut radius = shape.radius.unwrap_or(pho_theme::sizes::builtin(pho_theme::Size::Comfortable).base.radius);
        radius.control = 2.0;
        shape.radius = Some(radius);
        if let Some(offset) = &mut shape.radius_offset {
            offset.control = 0.0;
        }
    }
    Arc::new(def)
}

pub(crate) fn ribbon_inline_theme(choice: ThemeChoice) -> Arc<ThemeDef> {
    static SYSTEM: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_inline_def(ThemeChoice::System, WHITE, BLACK));
    static WHITE_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_inline_def(ThemeChoice::White, WHITE, WHITE));
    static DARK_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_inline_def(ThemeChoice::DarkGray, DARK_GRAY, DARK_GRAY));
    static BLACK_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_inline_def(ThemeChoice::Black, BLACK, BLACK));
    static COLORFUL_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_inline_def(ThemeChoice::Colorful, COLORFUL, COLORFUL));
    Arc::clone(match choice {
        ThemeChoice::System => &SYSTEM,
        ThemeChoice::White => &WHITE_DEF,
        ThemeChoice::DarkGray => &DARK_DEF,
        ThemeChoice::Black => &BLACK_DEF,
        ThemeChoice::Colorful => &COLORFUL_DEF,
    })
}

// The View Show group keeps the pinned Craft checkbox semantics. Its
// on-state is neutral rather than the suite's usual blue accent; the
// selected well contrasts with the mark and the ribbon itself.
fn ribbon_view_check_def(choice: ThemeChoice, light: Tokens, dark: Tokens) -> Arc<ThemeDef> {
    let mut def = (*ribbon_inline_def(choice, light, dark)).clone();
    for (pins, t) in [(&mut def.pins.light, light), (&mut def.pins.dark, dark)] {
        pin(pins, "surface.sunken", t.ribbon);
        pin(pins, "accent.solid", t.ribbon_inline_edge);
        pin(pins, "accent.pressed", t.text_secondary);
        pin(pins, "text.on_accent", t.ribbon);
    }
    Arc::new(def)
}

pub(crate) fn ribbon_view_check_theme(choice: ThemeChoice) -> Arc<ThemeDef> {
    static SYSTEM: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_view_check_def(ThemeChoice::System, WHITE, BLACK));
    static WHITE_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_view_check_def(ThemeChoice::White, WHITE, WHITE));
    static DARK_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_view_check_def(ThemeChoice::DarkGray, DARK_GRAY, DARK_GRAY));
    static BLACK_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_view_check_def(ThemeChoice::Black, BLACK, BLACK));
    static COLORFUL_DEF: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| ribbon_view_check_def(ThemeChoice::Colorful, COLORFUL, COLORFUL));
    Arc::clone(match choice {
        ThemeChoice::System => &SYSTEM,
        ThemeChoice::White => &WHITE_DEF,
        ThemeChoice::DarkGray => &DARK_DEF,
        ThemeChoice::Black => &BLACK_DEF,
        ThemeChoice::Colorful => &COLORFUL_DEF,
    })
}

fn profile_chip_def(choice: ThemeChoice) -> Arc<ThemeDef> {
    rectangular_button_def(choice, 2.0)
}

pub(crate) fn profile_chip_theme(choice: ThemeChoice) -> Arc<ThemeDef> {
    static SYSTEM: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| profile_chip_def(ThemeChoice::System));
    static WHITE: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| profile_chip_def(ThemeChoice::White));
    static DARK: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| profile_chip_def(ThemeChoice::DarkGray));
    static BLACK: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| profile_chip_def(ThemeChoice::Black));
    static COLORFUL: LazyLock<Arc<ThemeDef>> = LazyLock::new(|| profile_chip_def(ThemeChoice::Colorful));
    Arc::clone(match choice {
        ThemeChoice::System => &SYSTEM,
        ThemeChoice::White => &WHITE,
        ThemeChoice::DarkGray => &DARK,
        ThemeChoice::Black => &BLACK,
        ThemeChoice::Colorful => &COLORFUL,
    })
}

/// The suite theme used by both the shell and craft-ui's own controls for an Office choice/mode.
pub(crate) fn root_env(choice: ThemeChoice, mode: Mode) -> pho_ui::runtime::env::RootEnv {
    pho_ui::runtime::env::RootEnv::default().library_theme(Arc::clone(built_def(choice))).mode(mode)
}

fn style_for(theme: egui::Theme, t: Tokens) -> egui::Style {
    let mut style = match theme {
        egui::Theme::Dark => egui::Style { visuals: egui::Visuals::dark(), ..Default::default() },
        egui::Theme::Light => egui::Style { visuals: egui::Visuals::light(), ..Default::default() },
    };
    let tokens = t;
    let corner = egui::CornerRadius::same(radius::SM as u8);
    style.spacing.item_spacing = egui::vec2(spacing::SM, spacing::SM);
    style.spacing.button_padding = egui::vec2(spacing::MD, spacing::XS + 2.0);
    style.spacing.interact_size.y = size::CONTROL;
    style.spacing.scroll.bar_width = 10.0;
    style.visuals.dark_mode = theme == egui::Theme::Dark;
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
    style
}

fn install_styles(ctx: &egui::Context, choice: ThemeChoice, never_change: bool) {
    match choice {
        ThemeChoice::System => {
            ctx.set_style_of(egui::Theme::Light, style_for(egui::Theme::Light, Tokens::from_theme(ThemeChoice::White, never_change, false)));
            ctx.set_style_of(egui::Theme::Dark, style_for(egui::Theme::Dark, Tokens::from_theme(ThemeChoice::Black, never_change, true)));
        }
        ThemeChoice::White => {
            ctx.set_style_of(egui::Theme::Light, style_for(egui::Theme::Light, Tokens::from_theme(ThemeChoice::White, never_change, false)))
        }
        ThemeChoice::DarkGray => {
            ctx.set_style_of(egui::Theme::Dark, style_for(egui::Theme::Dark, Tokens::from_theme(ThemeChoice::DarkGray, never_change, true)))
        }
        ThemeChoice::Black => {
            ctx.set_style_of(egui::Theme::Dark, style_for(egui::Theme::Dark, Tokens::from_theme(ThemeChoice::Black, never_change, true)))
        }
        ThemeChoice::Colorful => {
            ctx.set_style_of(egui::Theme::Light, style_for(egui::Theme::Light, Tokens::from_theme(ThemeChoice::Colorful, never_change, false)))
        }
    }
}

/// Applies a persisted Office theme preference and page-color option immediately.
pub(crate) fn apply_preference(ctx: &egui::Context, preference: Option<&str>, never_change_page_color: bool) {
    let choice = ThemeChoice::from_preference(preference);
    let theme = match choice {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::White | ThemeChoice::Colorful => egui::ThemePreference::Light,
        ThemeChoice::DarkGray | ThemeChoice::Black => egui::ThemePreference::Dark,
    };
    ctx.set_theme(theme);
    ctx.data_mut(|data| data.insert_temp(state_id(), ThemeState { choice, never_change_page_color }));
    install_styles(ctx, choice, never_change_page_color);
    ctx.request_repaint();
}

/// Applies the shell spacing and Office White/Black base palettes once at startup.
pub(crate) fn install(ctx: &egui::Context) {
    install_styles(ctx, ThemeChoice::System, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_geometry_separator_tokens_are_local_and_exact() {
        for (choice, dark, edge, divider, status) in [
            (ThemeChoice::White, false, [255, 255, 255, 255], [224, 224, 224, 255], [245, 245, 245, 255]),
            (ThemeChoice::Black, true, [59, 58, 57, 255], [48, 48, 48, 255], [20, 20, 20, 255]),
            (ThemeChoice::DarkGray, true, [64, 64, 64, 255], [64, 64, 64, 255], [43, 43, 43, 255]),
            (ThemeChoice::Colorful, false, [224, 224, 224, 255], [224, 224, 224, 255], [245, 245, 245, 255]),
            (ThemeChoice::System, false, [255, 255, 255, 255], [224, 224, 224, 255], [245, 245, 245, 255]),
            (ThemeChoice::System, true, [59, 58, 57, 255], [48, 48, 48, 255], [20, 20, 20, 255]),
        ] {
            let tokens = Tokens::from_theme(choice, true, dark);
            assert_eq!(tokens.status_separator.to_array(), edge);
            assert_eq!(tokens.divider.to_array(), divider, "other separators unchanged");
            assert_eq!(tokens.status.to_array(), status, "existing status fill unchanged");
        }
    }

    #[test]
    fn tokens_resolve_for_all_office_themes_and_page_recolor_option() {
        for (choice, dark, expect_recolor, page) in [
            (ThemeChoice::System, false, false, WHITE_PAPER),
            (ThemeChoice::System, true, true, BLACK.page),
            (ThemeChoice::White, false, false, WHITE_PAPER),
            (ThemeChoice::DarkGray, true, true, DARK_GRAY.page),
            (ThemeChoice::Black, true, true, BLACK.page),
            (ThemeChoice::Colorful, false, false, WHITE_PAPER),
        ] {
            let t = Tokens::from_theme(choice, false, dark);
            assert_eq!(t.page_recolor, expect_recolor, "{choice:?} dark={dark}");
            assert_eq!(t.page, page, "{choice:?} dark={dark}");
            let keep = Tokens::from_theme(choice, true, dark);
            assert!(!keep.page_recolor, "never-change keeps paper: {choice:?} dark={dark}");
            assert_eq!(keep.page, WHITE_PAPER);
        }
        assert_ne!(Tokens::from_theme(ThemeChoice::Colorful, false, false).ribbon_accent, TRANSPARENT);
        assert_eq!(Tokens::from_theme(ThemeChoice::White, false, false).ribbon_accent, TRANSPARENT);
        assert_eq!(ThemeChoice::from_preference(Some("dark")), ThemeChoice::Black);
        assert_eq!(canonical_theme_preference("light"), Some(Some("white")));
        assert_eq!(canonical_theme_preference("neon"), None);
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
    fn modal_scope_uses_white_tokens_inside_dark_shell_and_restores_afterward() {
        let ctx = egui::Context::default();
        apply_preference(&ctx, Some("black"), true);
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            let before = tokens(ui);
            assert_eq!(before.text_primary, BLACK.text_primary);
            let previous = begin_dialog_theme(ui.ctx());
            assert_eq!(tokens(ui).text_primary, WHITE.text_primary);
            assert_eq!(tokens(ui).frame, WHITE.frame);
            end_dialog_theme(ui.ctx(), previous);
            assert_eq!(tokens(ui).text_primary, before.text_primary);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn semantic_tokens_meet_wcag_aa_and_primary_aaa_contrast_for_every_theme() {
        for choice in [ThemeChoice::White, ThemeChoice::DarkGray, ThemeChoice::Black, ThemeChoice::Colorful] {
            let dark = matches!(choice, ThemeChoice::DarkGray | ThemeChoice::Black);
            for never in [false, true] {
                let t = Tokens::from_theme(choice, never, dark);
                for (name, fg, bg) in [
                    ("primary/frame", t.text_primary, t.frame),
                    ("primary/raised", t.text_primary, t.raised),
                    ("primary/titlebar", t.text_primary, t.titlebar),
                    ("primary/ribbon", t.text_primary, t.ribbon),
                    ("primary/workspace", t.text_primary, t.workspace),
                    ("primary/workspace pane", t.text_primary, t.workspace_pane),
                    ("primary/selected", t.text_primary, t.selected),
                    ("primary/dashboard selected", t.text_primary, t.dashboard_selected),
                    ("primary/ribbon inline selected", t.text_primary, t.ribbon_inline_selected),
                ] {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 7.0, "{choice:?} {name} AAA contrast {ratio:.2}");
                }
                for (name, fg, bg) in [
                    ("table grid cell/raised", t.table_grid_border, t.raised),
                    ("settings edge/inset", t.options_edge, t.options_inset),
                    ("settings edge/raised", t.options_edge, t.raised),
                    ("settings focus/raised", t.options_focus, t.raised),
                    ("table grid selected edge/fill", t.focus_ring, t.selected),
                    ("table grid preview edge/raised", t.table_grid_preview, t.raised),
                    ("table grid focus/raised", t.focus_ring, t.raised),
                    ("dashboard edge/selected", t.dashboard_edge, t.dashboard_selected),
                    ("ribbon inline edge/selected", t.ribbon_inline_edge, t.ribbon_inline_selected),
                    ("ribbon check mark/well", t.ribbon, t.ribbon_inline_edge),
                ] {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 3.0, "{choice:?} {name} graphical contrast {ratio:.2}");
                }
                for (name, fg, bg) in [
                    ("secondary/frame", t.text_secondary, t.frame),
                    ("secondary/raised", t.text_secondary, t.raised),
                    ("secondary/ribbon", t.text_secondary, t.ribbon),
                    ("secondary/workspace", t.text_secondary, t.workspace),
                    ("secondary/workspace pane", t.text_secondary, t.workspace_pane),
                    ("accent_text/raised", t.accent_text, t.raised),
                    ("accent_text/frame", t.accent_text, t.frame),
                    ("accent_text/ribbon", t.accent_text, t.ribbon),
                    ("on_accent/accent", t.on_accent, t.accent),
                    ("page ink/page", if t.page_recolor { t.accent_text } else { t.accent }, t.page),
                ] {
                    let ratio = contrast(fg, bg);
                    assert!(ratio >= 4.5, "{choice:?} {name} AA contrast {ratio:.2}");
                }
            }
        }
    }

    #[test]
    fn apply_preference_stores_choice_and_page_color_for_repaint() {
        let ctx = egui::Context::default();
        apply_preference(&ctx, Some("colorful"), true);
        assert_eq!(stored_state(&ctx), ThemeState { choice: ThemeChoice::Colorful, never_change_page_color: true });
        apply_preference(&ctx, Some("dark"), false);
        assert_eq!(stored_state(&ctx), ThemeState { choice: ThemeChoice::Black, never_change_page_color: false });
        apply_preference(&ctx, Some("neon"), false);
        assert_eq!(active_theme(&ctx), ThemeChoice::System);
    }

    #[test]
    fn craft_theme_defs_resolve_without_breaking_suite_default() {
        let _ = root_env(ThemeChoice::System, Mode::Light);
        for choice in [ThemeChoice::System, ThemeChoice::White, ThemeChoice::DarkGray, ThemeChoice::Black, ThemeChoice::Colorful] {
            let env = root_env(choice, Mode::Light);
            let _ = env;
        }
    }
}
