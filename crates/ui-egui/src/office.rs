//! Reusable Office-style chrome components shared by the editor shell (and later Sheets/Presentations).
//!
//! These helpers own only layout, theme tokens and accessible labels; they take no document or
//! engine state, so another suite app can reuse the same titlebar, ribbon, Backstage, modal dialog,
//! Navigation pane and status-bar building blocks.

use egui::{Align, Layout, RichText, Ui};
use pho_theme::ControlSize;
use pho_ui::contract::{Bind, Pad, Props as _, Show as _, ShowContainer as _};
use pho_ui::dialog::{Alert, Dialog};
use pho_ui::display::Icon;
use pho_ui::runtime::env::ThemeScope;
use pho_ui::shell::{Caption, CaptionButton, CaptionEnd, CaptionPlan, Captions};
use pho_window::policy::Frame;

use crate::icons::UiIcon;
use crate::theme;

/// Which end of the header a caption group sits at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptionSide {
    Left,
    Right,
}

/// App-drawn captions from the frame policy applied to the viewport builder (family + desktop layout).
pub(crate) fn captions_for_frame(frame: &Frame) -> Option<(Captions, CaptionPlan)> {
    match frame {
        Frame::Integrated(captions) if !captions.is_empty() => {
            let plan = CaptionPlan::new(captions, false);
            Some((captions.clone(), plan))
        }
        _ => None,
    }
}

/// The current viewport's app-drawn captions from craft-window policy (family + layout), if any.
pub(crate) fn app_captions(_ctx: &egui::Context) -> Option<(Captions, CaptionPlan)> {
    captions_for_frame(crate::window_frame())
}

/// Whether the current viewport has an app-drawn integrated frame (so edge-resize zones apply).
pub(crate) fn has_integrated_frame(_ctx: &egui::Context) -> bool {
    matches!(crate::window_frame(), Frame::Integrated(_))
}

/// Left/right titlebar inset for macOS traffic lights: follows `MacInset.lights_right` and fullscreen (none).
pub(crate) fn titlebar_insets(ctx: &egui::Context) -> (f32, f32) {
    if ctx.input(|input| input.viewport().fullscreen.unwrap_or(false)) {
        return (0.0, 0.0);
    }
    match crate::window_frame() {
        Frame::Inset(inset) if inset.lights_right => (0.0, inset.leading),
        Frame::Inset(inset) => (inset.leading, 0.0),
        _ => (0.0, 0.0),
    }
}

/// Renders the caption buttons of one end with craft-window's family and layout; clicks act on the viewport.
pub(crate) fn caption_buttons_for(
    ui: &mut Ui,
    captions: &Captions,
    plan: &CaptionPlan,
    side: CaptionSide,
    viewport: Option<egui::ViewportId>,
    maximized: bool,
) {
    let mut render = |caption: Caption, outermost: Option<CaptionEnd>| {
        let button = CaptionButton::new(caption, captions.family).maximized(maximized);
        let button = if let Some(end) = outermost { button.outermost(end) } else { button };
        let response = button.show(ui);
        if response.clicked() {
            let command = match caption {
                Caption::Minimize => egui::ViewportCommand::Minimized(true),
                Caption::Maximize => egui::ViewportCommand::Maximized(!maximized),
                Caption::Close => egui::ViewportCommand::Close,
                _ => return,
            };
            match viewport {
                Some(viewport) => ui.ctx().send_viewport_cmd_to(viewport, command),
                None => ui.ctx().send_viewport_cmd(command),
            }
        }
    };
    match side {
        CaptionSide::Left => {
            for (index, caption) in plan.left().iter().enumerate() {
                render(*caption, (index == 0).then_some(CaptionEnd::Left));
            }
        }
        CaptionSide::Right => {
            let len = plan.right().len();
            for (index, caption) in plan.right().iter().enumerate().rev() {
                render(*caption, (index + 1 == len).then_some(CaptionEnd::Right));
            }
        }
    }
}

/// Tooltip + AccessKit description for a disabled control (egui skips plain hover tooltips when disabled).
pub(crate) fn disabled_tip(response: egui::Response, text: &str) -> egui::Response {
    response.describe_for_accessibility(text);
    response.on_disabled_hover_text(text)
}

/// Tooltip helper: enabled responses use the regular hover tooltip, disabled ones the disabled path.
pub(crate) fn tip(response: egui::Response, enabled: bool, text: &str) -> egui::Response {
    if enabled { response.on_hover_text(text) } else { disabled_tip(response, text) }
}

/// Word-style AutoSave control: text label outside, then outlined switch pill with knob and On/Off text.
pub(crate) fn auto_save_pill(ui: &mut Ui, tokens: theme::Tokens, enabled: bool) -> bool {
    let label = crate::i18n::t("AutoSave");
    let state = if enabled { crate::i18n::t("On") } else { crate::i18n::t("Off") };
    let accessible = if enabled { crate::i18n::t("AutoSave On") } else { crate::i18n::t("AutoSave Off") };
    let font = egui::FontId::proportional(theme::font::TITLE);
    let label_width = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), tokens.text_primary).size().x;
    let state_font = egui::FontId::proportional(theme::font::CAPTION);
    let state_width = ui.painter().layout_no_wrap(state.to_owned(), state_font.clone(), tokens.text_primary).size().x;
    let pill_width = (state_width + 29.0).max(46.0);
    let gap = 8.0;
    let height = 24.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(label_width + gap + pill_width, height), egui::Sense::click());
    ui.painter().text(egui::pos2(rect.left(), rect.center().y), egui::Align2::LEFT_CENTER, label, font, tokens.text_primary);
    let pill = egui::Rect::from_min_size(egui::pos2(rect.left() + label_width + gap, rect.center().y - 11.0), egui::vec2(pill_width, 22.0));
    ui.painter().rect_filled(pill, 11.0, tokens.titlebar);
    ui.painter().rect_stroke(
        pill,
        11.0,
        egui::Stroke::new(1.2, if enabled { tokens.accent } else { tokens.text_secondary }),
        egui::StrokeKind::Inside,
    );
    let knob_x = if enabled { pill.right() - 11.5 } else { pill.left() + 11.5 };
    ui.painter().circle_filled(egui::pos2(knob_x, pill.center().y), 7.5, if enabled { tokens.accent } else { tokens.text_secondary });
    let text_x = pill.center().x + if enabled { -9.5 } else { 9.5 };
    ui.painter().text(egui::pos2(text_x, pill.center().y), egui::Align2::CENTER_CENTER, state, state_font, tokens.text_primary);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, accessible.to_owned()));
    let clicked = response.clicked();
    response.on_hover_text(format!("{accessible} — {}", crate::i18n::t("Local recovery-draft autosave (no cloud AutoSave)")));
    clicked
}

/// Wide, fixed-slot command Search in the title row. Paint and interact with the same rectangle.
pub(crate) fn search_box(ui: &mut Ui, tokens: theme::Tokens, label: &str, tooltip: &str, enabled: bool) -> egui::Response {
    let rect = ui.max_rect();
    // Retain the field's parent geometry even though its exact paint and child layout are explicit.
    ui.expand_to_include_rect(rect);
    ui.painter().rect(rect, theme::radius::TITLE_SEARCH, tokens.sunken, egui::Stroke::new(1.0, tokens.title_search_border), egui::StrokeKind::Inside);
    let mut contents = ui.new_child(
        egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(theme::spacing::MD - 1.0, 0.0))).layout(Layout::left_to_right(Align::Center)),
    );
    contents.spacing_mut().item_spacing.x = theme::spacing::MD;
    let _ = Icon::new(crate::icons::spec(UiIcon::Search)).show(&mut contents);
    contents.label(RichText::new(label).size(theme::font::LABEL).color(tokens.text_secondary));
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::click_and_drag() };
    let response = ui.interact(rect, ui.make_persistent_id("pho-docs-top-search"), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.to_owned()));
    tip(response, enabled, tooltip)
}

/// Local profile/account placeholder chip (no account or cloud identity).
pub(crate) fn account_placeholder(ui: &mut Ui, tokens: theme::Tokens, label: &str, tooltip: &str) {
    let profile = ui.add(
        egui::Button::new(RichText::new(label).size(theme::font::CAPTION).strong().color(tokens.accent_text))
            .fill(tokens.selected)
            .stroke(egui::Stroke::new(1.0, tokens.accent_border))
            .corner_radius(12.0)
            .min_size(egui::vec2(34.0, 24.0)),
    );
    profile.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip.to_owned()));
    profile.on_hover_text(tooltip);
}

/// An inset Word-style Ribbon card within the existing fixed-height band.
pub(crate) fn ribbon_surface(ui: &mut Ui, tokens: theme::Tokens, add: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    let (band, _) = ui.allocate_exact_size(egui::vec2(width, theme::size::RIBBON), egui::Sense::hover());
    let card = band.shrink2(egui::vec2(theme::spacing::SM, 0.0));
    ui.painter().rect_filled(band, 0.0, tokens.chrome);
    ui.painter().rect(card, theme::radius::RIBBON, tokens.ribbon, egui::Stroke::new(1.0, tokens.ribbon_card_border), egui::StrokeKind::Inside);
    if tokens.ribbon_accent.a() > 0 {
        // Keep the Colorful theme's existing accent inside the rounded top edge.
        ui.painter().rect_filled(
            egui::Rect::from_min_max(
                card.left_top() + egui::vec2(theme::radius::RIBBON, 1.0),
                card.right_top() + egui::vec2(-theme::radius::RIBBON, 4.0),
            ),
            0.0,
            tokens.ribbon_accent,
        );
    }
    // A small interior clearance keeps captions and interactive controls off the card edge.
    // The outer band's allocation, vertical content geometry and child identity stay unchanged.
    let inner = card.shrink(theme::spacing::XS);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    add(&mut child);
}

/// A ribbon group: content with the group caption pinned to the bottom and an optional launcher.
pub(crate) fn ribbon_group(ui: &mut Ui, tokens: theme::Tokens, label: &str, add: impl FnOnce(&mut Ui)) {
    let _ = ribbon_group_with_launcher(ui, tokens, label, add, None);
}

/// Explicit centered receipt class for the classic View ribbon. The shared
/// natural centered caption paint does not change the existing owner class.
pub(crate) fn ribbon_group_centered(ui: &mut Ui, tokens: theme::Tokens, label: &str, add: impl FnOnce(&mut Ui)) {
    let _ = ribbon_group_with_launcher_layout(ui, tokens, label, add, None, Some(RibbonGroupLayout::Centered));
}

/// Actual existing group geometry, including its caption and optional launcher.
pub(crate) struct RibbonGroupReceipt {
    pub clicked: bool,
    pub scope: egui::Id,
    pub rect: egui::Rect,
    pub launcher: Option<egui::Id>,
    pub balanced_caption: Option<egui::Id>,
    pub legacy_caption: Option<egui::Id>,
}

/// Ribbon group with an optional bottom-right dialog launcher; returns its existing response.
pub(crate) fn ribbon_group_with_launcher(
    ui: &mut Ui,
    tokens: theme::Tokens,
    label: &str,
    add: impl FnOnce(&mut Ui),
    launcher: Option<(&'static str, &'static str)>,
) -> RibbonGroupReceipt {
    ribbon_group_with_launcher_scoped(ui, tokens, label, add, launcher, None)
}

/// Balanced wide Paragraph uses a distinct actual group scope with the same
/// outer parent allocation as the legacy vertical group. Other groups keep
/// the legacy caption receipt class and existing command owner scopes.
pub(crate) fn ribbon_group_with_launcher_scoped(
    ui: &mut Ui,
    tokens: theme::Tokens,
    label: &str,
    add: impl FnOnce(&mut Ui),
    launcher: Option<(&'static str, &'static str)>,
    balanced_scope: Option<egui::Id>,
) -> RibbonGroupReceipt {
    ribbon_group_with_launcher_layout(ui, tokens, label, add, launcher, balanced_scope.map(RibbonGroupLayout::BalancedParagraph))
}

// Font uses its own never-reused measured scope and legacy caption receipt
// class. Centering its natural caption must not inherit Paragraph's owner class.
pub(crate) fn ribbon_group_with_launcher_dense_font(
    ui: &mut Ui,
    tokens: theme::Tokens,
    label: &str,
    add: impl FnOnce(&mut Ui),
    launcher: Option<(&'static str, &'static str)>,
    scope: egui::Id,
) -> RibbonGroupReceipt {
    ribbon_group_with_launcher_layout(ui, tokens, label, add, launcher, Some(RibbonGroupLayout::DenseFont(scope)))
}

#[derive(Clone, Copy)]
enum RibbonGroupLayout {
    Centered,
    BalancedParagraph(egui::Id),
    DenseFont(egui::Id),
}

fn ribbon_group_with_launcher_layout(
    ui: &mut Ui,
    tokens: theme::Tokens,
    label: &str,
    add: impl FnOnce(&mut Ui),
    launcher: Option<(&'static str, &'static str)>,
    scoped_layout: Option<RibbonGroupLayout>,
) -> RibbonGroupReceipt {
    let mut clicked = false;
    let mut launcher_id = None;
    let mut balanced_caption = None;
    let mut legacy_caption = None;
    let add_group = |ui: &mut Ui| {
        ui.set_min_height((theme::size::RIBBON - 8.0).max(24.0));
        add(ui);
        let mut group_width = ui.min_rect().width().max(40.0);
        let balanced_identity = matches!(scoped_layout, Some(RibbonGroupLayout::Centered | RibbonGroupLayout::BalancedParagraph(_)));
        // All groups now share the same natural centered caption layout.
        // Keep the legacy receipt field separate for its existing input route.
        let caption = egui::WidgetText::from(RichText::new(label).size(theme::font::CAPTION).color(tokens.text_secondary));
        let caption_galley = caption.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::FontSelection::Default);
        group_width = group_width.max(caption_galley.size().x + if launcher.is_some() { 40.0 } else { 14.0 });
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.allocate_ui_with_layout(egui::vec2(group_width, 16.0), Layout::left_to_right(Align::Center), |ui| {
                let rect = ui.available_rect_before_wrap();
                ui.set_min_size(egui::vec2(group_width, 16.0));
                let mut caption_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_center_size(rect.center(), caption_galley.size()))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                // Retain actual natural text bounds and screen-reader focus.
                let caption_id = caption_ui.add(egui::Label::new(caption_galley)).id;
                if balanced_identity {
                    balanced_caption = Some(caption_id);
                } else {
                    legacy_caption = Some(caption_id);
                }
                if let Some((symbol, tooltip)) = launcher {
                    let mut launcher_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(egui::Rect::from_min_size(egui::pos2(rect.right() - 16.0, rect.center().y - 8.0), egui::vec2(16.0, 16.0)))
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    let (activated, id) = group_launcher(&mut launcher_ui, tokens, symbol, tooltip, true);
                    clicked = activated;
                    launcher_id = Some(id);
                }
            });
        });
        ui.unique_id()
    };
    let group = if let Some(RibbonGroupLayout::BalancedParagraph(scope) | RibbonGroupLayout::DenseFont(scope)) = scoped_layout {
        ui.scope_builder(egui::UiBuilder::new().scope_id(scope).layout(Layout::top_down(Align::Min)), add_group)
    } else {
        ui.vertical(add_group)
    };
    RibbonGroupReceipt {
        clicked,
        scope: group.inner,
        rect: group.response.rect.intersect(ui.clip_rect()),
        launcher: launcher_id,
        balanced_caption,
        legacy_caption,
    }
}

/// Group launcher arrow (the small dialog launcher in the bottom-right of a ribbon group).
pub(crate) fn group_launcher(ui: &mut Ui, tokens: theme::Tokens, _label: &str, tooltip: &str, enabled: bool) -> (bool, egui::Id) {
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tooltip.to_owned()));
    let color = if enabled { tokens.text_secondary } else { tokens.divider };
    if enabled && (response.hovered() || response.has_focus()) {
        let fill = if response.is_pointer_button_down_on() { tokens.pressed } else { tokens.hover };
        ui.painter().rect_filled(rect, theme::radius::SM, fill);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, theme::radius::SM, egui::Stroke::new(1.0, tokens.focus_ring), egui::StrokeKind::Inside);
    }
    let stroke = egui::Stroke::new(1.0, color);
    // A small open corner with a diagonal arrow pointing out of it: the
    // conventional dialog launcher, not the opposite-direction expand arrow.
    let corner = rect.min + egui::vec2(4.0, 4.0);
    ui.painter().line_segment([corner, corner + egui::vec2(6.0, 0.0)], stroke);
    ui.painter().line_segment([corner, corner + egui::vec2(0.0, 6.0)], stroke);
    let end = rect.max - egui::vec2(4.0, 4.0);
    ui.painter().line_segment([corner + egui::vec2(2.0, 2.0), end], stroke);
    ui.painter().line_segment([end, end - egui::vec2(4.0, 0.0)], stroke);
    ui.painter().line_segment([end, end - egui::vec2(0.0, 4.0)], stroke);
    let clicked = response.clicked();
    let id = response.id;
    let _ = tip(response, enabled, tooltip);
    (clicked, id)
}

/// A flat ribbon tab button with an accent underline when selected.
pub(crate) fn ribbon_tab(ui: &mut Ui, tokens: theme::Tokens, label: &str, active: bool) -> bool {
    let response = ui.add(egui::Button::new(RichText::new(label).size(theme::font::LABEL).color(tokens.text_primary)).frame(false));
    let rect = response.rect;
    if active {
        ui.painter().line_segment(
            [egui::pos2(rect.left() + 4.0, rect.bottom() - 1.0), egui::pos2(rect.right() - 4.0, rect.bottom() - 1.0)],
            egui::Stroke::new(2.0, tokens.accent),
        );
    }
    response.clicked()
}

/// The File rail uses Word-like 40-point full-width rows. Selection and
/// keyboard focus are distinct; the actual hit and accessibility rect is
/// exactly the painted row, not a small label-sized pill.
pub(crate) fn rail_item(
    ui: &mut Ui,
    tokens: theme::Tokens,
    label: &'static str,
    icon: UiIcon,
    selected: bool,
    enabled: bool,
    tooltip: &str,
) -> egui::Response {
    let shown = ui.add_enabled_ui(enabled, |ui| {
        let back = icon == UiIcon::Back;
        let height = if back { theme::size::BACKSTAGE_BACK } else { theme::size::BACKSTAGE_ROW };
        let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::click());
        response.widget_info(|| {
            if back {
                egui::WidgetInfo::labeled(egui::Role::Button, enabled, label)
            } else {
                egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, label)
            }
        });
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let ink = if enabled { tokens.text_primary } else { tokens.text_secondary.gamma_multiply(0.6) };
        if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
            painter.rect_filled(rect, 0.0, if response.is_pointer_button_down_on() { tokens.pressed } else { tokens.hover });
        }
        if selected {
            painter.rect_stroke(rect.shrink(1.0), 0.0, egui::Stroke::new(2.0, tokens.text_primary), egui::StrokeKind::Inside);
            painter.rect_filled(
                egui::Rect::from_min_max(egui::pos2(rect.left() + 3.0, rect.top() + 4.0), egui::pos2(rect.left() + 5.0, rect.bottom() - 4.0)),
                0.0,
                tokens.accent,
            );
        }
        if enabled && response.has_focus() {
            painter.rect_stroke(rect.shrink(1.0), 0.0, egui::Stroke::new(2.0, tokens.focus_ring), egui::StrokeKind::Inside);
        }
        let icon_center = egui::pos2(rect.left() + 25.0, rect.center().y);
        if back {
            painter.circle_stroke(icon_center, 10.0, egui::Stroke::new(1.0, ink));
        }
        let icon_side = if back { 14.0 } else { 16.0 };
        let icon_rect = egui::Rect::from_center_size(icon_center, egui::vec2(icon_side, icon_side));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(icon_rect).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
        child.set_clip_rect(icon_rect.intersect(ui.clip_rect()));
        let _ = Icon::new(crate::icons::spec(icon)).size(if back { ControlSize::Sm } else { ControlSize::Md }).show(&mut child);
        if !back {
            painter.text(
                egui::pos2(rect.left() + 43.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(theme::font::LABEL),
                ink,
            );
        }
        if response.gained_focus() && (rect.top() < ui.clip_rect().top() + 2.0 || rect.bottom() > ui.clip_rect().bottom() - 2.0) {
            response.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
        }
        response
    });
    tip(shown.inner, enabled, tooltip)
}

pub(crate) fn backstage_rail_separator(ui: &mut Ui, tokens: theme::Tokens, height: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    ui.painter().line_segment(
        [egui::pos2(rect.left() + 20.0, rect.center().y), egui::pos2(rect.right() - 20.0, rect.center().y)],
        egui::Stroke::new(1.0, tokens.divider),
    );
}

/// Bounded legacy Office modal for local immediate-action forms. It uses
/// the existing Craft modal trap and light legacy role;
/// only the sizing/backdrop change for callers with a pinned footer.
pub(crate) fn bounded_dialog_shell<R>(ui: &mut Ui, title: &'static str, open: &mut bool, width: f32, body: impl FnMut(&mut Ui) -> R) -> Option<R> {
    bounded_dialog_shell_receipt(ui, title, open, width, body).0
}

/// Actual live, non-measuring dialog body receipt for a caller-specific input
/// owner. Existing unobserved callers keep exactly the same modal shell.
pub(crate) fn bounded_dialog_shell_receipt<R>(
    ui: &mut Ui,
    title: &'static str,
    open: &mut bool,
    width: f32,
    mut body: impl FnMut(&mut Ui) -> R,
) -> (Option<R>, Option<egui::Id>) {
    let mut result = None;
    let mut live = None;
    let previous = theme::begin_dialog_theme(ui.ctx());
    pho_ui::layout_components::Stack::new().theme(ThemeScope::new().theme(theme::dialog_theme())).show(ui, |ui, _cx| {
        let mut ambient_style = ui.style().as_ref().clone();
        ambient_style.visuals = egui::Visuals::light();
        ui.set_style(ambient_style);
        let dialog = Dialog::new(title);
        let dialog = if width < 300.0 { dialog.least_width(pho_ui::contract::LeastWidth::Popup) } else { dialog };
        let shown = dialog
            .pad(Pad::Control)
            .backdrop(pho_ui::runtime::overlay::Backdrop::None)
            .overlay(|overlay| {
                overlay.fit(pho_ui::contract::overlay::OverlayFit::ContentCapped(pho_ui::contract::overlay::ViewportShare::new(0.94, 0.96)))
            })
            .opened(Bind::bound(open))
            .show(ui, |ui, cx| {
                if !pho_ui::runtime::measure::active(ui.ctx()) && !ui.is_sizing_pass() && cx.is_open() && !cx.is_exiting() {
                    live = Some(cx.resolved.id);
                }
                let mut style = ui.style().as_ref().clone();
                style.visuals = egui::Visuals::light();
                ui.set_style(style);
                ui.set_min_width(width);
                ui.set_max_width(width);
                result = Some(body(ui));
                let _ = ui.allocate_space(egui::vec2(1.0, theme::spacing::SM));
            });
        if shown.closed.is_some() || !*open || live != Some(shown.response.id) {
            live = None;
        }
    });
    theme::end_dialog_theme(ui.ctx(), previous);
    (result, live)
}

/// Zoom alone needs a live modal receipt for its staged local transaction.
/// Keep the same bounded Office shell as bounded_dialog_shell, and expose
/// only the actual non-measure resolved modal identity and close reason.
pub(crate) struct ZoomDialogShellReceipt {
    pub(crate) live: Option<egui::Id>,
    pub(crate) closed: Option<pho_ui::runtime::overlay::CloseReason>,
}

pub(crate) fn zoom_dialog_shell(
    ui: &mut Ui,
    title: &'static str,
    open: &mut bool,
    dismiss_id: Option<egui::Id>,
    body: impl FnMut(&mut Ui, bool),
) -> ZoomDialogShellReceipt {
    local_modal_shell(ui, title, open, 284.0, dismiss_id, body)
}

pub(crate) fn local_modal_shell(
    ui: &mut Ui,
    title: &'static str,
    open: &mut bool,
    width: f32,
    dismiss_id: Option<egui::Id>,
    mut body: impl FnMut(&mut Ui, bool),
) -> ZoomDialogShellReceipt {
    let mut live = None;
    let mut closed = None;
    let previous = theme::begin_dialog_theme(ui.ctx());
    pho_ui::layout_components::Stack::new().theme(ThemeScope::new().theme(theme::dialog_theme())).show(ui, |ui, _cx| {
        let mut ambient = ui.style().as_ref().clone();
        ambient.visuals = egui::Visuals::light();
        ui.set_style(ambient);
        let dialog = Dialog::new(title);
        let dialog = if width < 300.0 { dialog.least_width(pho_ui::contract::LeastWidth::Popup) } else { dialog };
        let shown = dialog
            .pad(Pad::Control)
            .backdrop(pho_ui::runtime::overlay::Backdrop::None)
            .overlay(|overlay| {
                overlay.fit(pho_ui::contract::overlay::OverlayFit::ContentCapped(pho_ui::contract::overlay::ViewportShare::new(0.94, 0.96)))
            })
            .opened(Bind::bound(open))
            .show(ui, |ui, cx| {
                let mut style = ui.style().as_ref().clone();
                style.visuals = egui::Visuals::light();
                ui.set_style(style);
                ui.set_min_width(width);
                ui.set_max_width(width);
                let actual = !pho_ui::runtime::measure::active(ui.ctx()) && !ui.is_sizing_pass() && cx.is_open() && !cx.is_exiting();
                if actual {
                    live = Some(cx.resolved.id);
                    if dismiss_id == live {
                        cx.request_close_as(pho_ui::runtime::overlay::CloseReason::Escape);
                    }
                }
                body(ui, actual);
                let _ = ui.allocate_space(egui::vec2(1.0, theme::spacing::SM));
            });
        closed = shown.closed;
        if closed.is_some() || !*open || live != Some(shown.response.id) {
            live = None;
        }
    });
    theme::end_dialog_theme(ui.ctx(), previous);
    ZoomDialogShellReceipt { live, closed }
}

/// Preserve Craft's true AlertDialog role and close/default behavior, with
/// the modern theme-specific rectangular Office button role. The existing
/// pinned Alert API does not expose its own backdrop or header layout.
pub(crate) fn show_notice(ui: &mut Ui, title: &str, body: &str) -> bool {
    let mut closed = false;
    // The caller's pending Notice is the authoritative open state. Craft's
    // own unbound prompt memory otherwise stays closed when a later error
    // reuses the same slot, even with a different title/message.
    let mut open = true;
    pho_ui::layout_components::Stack::new().fill_width().theme(ThemeScope::new().theme(theme::notice_theme(theme::active_theme(ui.ctx())))).show(
        ui,
        |ui, _cx| {
            closed = Alert::new(title.to_owned(), body.to_owned()).opened(Bind::bound(&mut open)).show(ui).closed.is_some();
        },
    );
    closed || !open
}

/// Modern Word confirmation role: ambient light/dark theme, bounded prompt,
/// no visual scrim. The Craft modal retains the actual input trap.
pub(crate) fn confirmation_dialog_shell(ui: &mut Ui, title: &'static str, open: &mut bool, mut body: impl FnMut(&mut Ui)) -> bool {
    let shown = Dialog::prompt(title)
        .pad(Pad::Control)
        .backdrop(pho_ui::runtime::overlay::Backdrop::None)
        .overlay(|overlay| {
            overlay.fit(pho_ui::contract::overlay::OverlayFit::ContentCapped(pho_ui::contract::overlay::ViewportShare::new(0.94, 0.96)))
        })
        .opened(Bind::bound(open))
        .show(ui, |ui, _cx| {
            let width = 420.0_f32.min(ui.ctx().content_rect().width() - 48.0).max(220.0);
            ui.set_min_width(width);
            ui.set_max_width(width);
            egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| body(ui));
            let _ = ui.allocate_space(egui::vec2(1.0, theme::spacing::SM));
        });
    shown.output.closed.is_some()
}

pub(crate) fn confirmation_heading(ui: &mut Ui, tokens: theme::Tokens, label: &str) {
    ui.label(RichText::new(label).size(18.0).strong().color(tokens.accent_text));
}

/// The confirmation's known metadata is static, not a location chooser.
pub(crate) fn confirmation_metadata(ui: &mut Ui, tokens: theme::Tokens, label: &str, value: &str) {
    ui.label(RichText::new(label).size(theme::font::LABEL).color(tokens.text_primary));
    egui::Frame::new()
        .fill(tokens.sunken)
        .stroke(egui::Stroke::new(1.0, tokens.border))
        .corner_radius(2.0)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(value).color(tokens.text_primary)).truncate()).on_hover_text(value);
        });
}

pub(crate) fn confirmation_action_row(ui: &mut Ui, tokens: theme::Tokens, labels: [(&str, f32); 3]) -> [bool; 3] {
    let mut picked = [false; 3];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let font = egui::FontId::proportional(theme::font::LABEL);
        let width = labels
            .iter()
            .map(|(label, min)| min.max(ui.painter().layout_no_wrap((*label).to_owned(), font.clone(), tokens.text_primary).size().x + 14.0))
            .sum::<f32>()
            + 16.0;
        let gap = (ui.available_width() - width - 8.0).max(0.0);
        if gap > 0.0 {
            ui.add_space(gap);
        }
        for (index, (label, min)) in labels.into_iter().enumerate() {
            picked[index] = confirmation_action_button(ui, tokens, label, min, index == 0).clicked();
        }
    });
    picked
}

/// Unlike legacy editing forms, modern confirmation has a filled primary
/// action and outlined text-only secondary actions of the same hit height.
pub(crate) fn confirmation_action_button(ui: &mut Ui, tokens: theme::Tokens, label: &str, width: f32, primary: bool) -> egui::Response {
    if !primary {
        return dialog_action_button(ui, tokens, label, width, true, false);
    }
    let font = egui::FontId::proportional(theme::font::LABEL);
    let needed = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), tokens.text_primary).size().x + 14.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width.max(needed), 24.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let fill = if response.is_pointer_button_down_on() {
        tokens.accent.gamma_multiply(0.82)
    } else if response.hovered() {
        tokens.accent.gamma_multiply(0.92)
    } else {
        tokens.accent
    };
    let stroke = if response.has_focus() { egui::Stroke::new(2.0, tokens.focus_ring) } else { egui::Stroke::NONE };
    ui.painter().rect(rect.shrink(0.5), 3.0, fill, stroke, egui::StrokeKind::Inside);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, font, tokens.on_accent);
    response
}

/// Compact, read-only statistics modal. Craft owns focus and title/Escape dismissal.
pub(crate) fn statistics_dialog_shell(ui: &mut Ui, title: &'static str, open: &mut bool, mut body: impl FnMut(&mut Ui)) {
    let previous = theme::begin_dialog_theme(ui.ctx());
    pho_ui::layout_components::Stack::new().theme(ThemeScope::new().theme(theme::dialog_theme())).show(ui, |ui, _cx| {
        let mut style = ui.style().as_ref().clone();
        style.visuals = egui::Visuals::light();
        ui.set_style(style);
        Dialog::new(title).pad(Pad::Control).least_width(pho_ui::contract::LeastWidth::Popup).opened(Bind::bound(open)).show(ui, |ui, _cx| {
            let mut style = ui.style().as_ref().clone();
            style.visuals = egui::Visuals::light();
            ui.set_style(style);
            ui.set_min_width(244.0);
            ui.set_max_width(244.0);
            body(ui);
        });
    });
    theme::end_dialog_theme(ui.ctx(), previous);
}

/// Font-only Office modal shell; return a witness from the actually shown live modal body.
/// The container's resolved id, not the egui area/layer id, is Craft's modal id.
/// The body has its own bounded scroller and the actual footer stands outside it.
pub(crate) struct FontDialogReceipt {
    pub live: Option<egui::Id>,
    pub closed: bool,
    pub dismiss_requested: bool,
}

pub(crate) fn font_dialog_shell(
    ui: &mut Ui,
    title: &'static str,
    open: &mut bool,
    width: f32,
    dismiss_id: Option<egui::Id>,
    mut body: impl FnMut(&mut Ui, egui::Rect),
    mut footer: impl FnMut(&mut Ui) -> bool,
) -> FontDialogReceipt {
    let mut receipt = FontDialogReceipt { live: None, closed: false, dismiss_requested: false };
    let previous = theme::begin_dialog_theme(ui.ctx());
    pho_ui::layout_components::Stack::new().theme(ThemeScope::new().theme(theme::dialog_theme())).show(ui, |ui, _cx| {
        let mut ambient_style = ui.style().as_ref().clone();
        ambient_style.visuals = egui::Visuals::light();
        ui.set_style(ambient_style);
        let shown = Dialog::new(title)
            .pad(Pad::Control)
            .backdrop(pho_ui::runtime::overlay::Backdrop::None)
            .opened(Bind::bound(open))
            .overlay(|overlay| {
                overlay
                    .fit(pho_ui::contract::overlay::OverlayFit::ContentCapped(pho_ui::contract::overlay::ViewportShare::new(0.94, 0.96)))
                    .body_scroll(false)
            })
            .footer(|ui, cx| {
                let mut style = ui.style().as_ref().clone();
                style.visuals = egui::Visuals::light();
                ui.set_style(style);
                // The footer must not measure the whole viewport merely because its Close
                // is right-aligned. Share the same local width target, within its real offer.
                let offered = ui.available_width();
                let footer_width = if offered.is_finite() { width.min(offered.max(0.0)) } else { width };
                ui.set_min_width(footer_width);
                ui.set_max_width(footer_width);
                // This is a real Close (immediate edits), not an OK/Cancel transaction.
                if footer(ui) && !pho_ui::runtime::measure::active(ui.ctx()) && !ui.is_sizing_pass() {
                    cx.request_close();
                }
            })
            .show(ui, |ui, cx| {
                let mut style = ui.style().as_ref().clone();
                style.visuals = egui::Visuals::light();
                ui.set_style(style);
                let offered = cx.rect.width();
                let body_width = if offered.is_finite() { width.min(offered.max(0.0)) } else { width };
                ui.set_min_width(body_width);
                ui.set_max_width(body_width);
                if !pho_ui::runtime::measure::active(ui.ctx()) && !ui.is_sizing_pass() && cx.is_open() && !cx.is_exiting() {
                    receipt.live = Some(cx.resolved.id);
                    if dismiss_id == receipt.live {
                        // The current real body's resolved id is the same actual
                        // scoped modal that received Escape, not an inferred flag.
                        cx.request_close_as(pho_ui::runtime::overlay::CloseReason::Escape);
                        receipt.dismiss_requested = true;
                    }
                }
                body(ui, cx.rect);
            });
        receipt.closed = shown.closed.is_some();
        receipt.dismiss_requested &= dismiss_id == Some(shown.response.id);
        if receipt.closed || !*open || receipt.live != Some(shown.response.id) {
            receipt.live = None;
        }
    });
    theme::end_dialog_theme(ui.ctx(), previous);
    receipt
}

/// Outcome of the reusable Options dialog footer/close handling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OptionsDialogOutcome {
    Open,
    Accepted,
    Cancelled,
}

/// Word Options uses a flat, text-only category rail and distinct rectangular
/// footer buttons. Keep its modal rules while letting each column scroll.
pub(crate) fn options_dialog(
    ui: &mut Ui,
    title: &'static str,
    open: &mut bool,
    nav: &[(&'static str, bool, &'static str, crate::icons::UiIcon)],
    selected: usize,
    on_nav: &mut dyn FnMut(usize) -> usize,
    mut body: impl FnMut(&mut Ui),
) -> OptionsDialogOutcome {
    let tokens = theme::tokens(ui);
    let view = ui.ctx().input(|input| input.viewport_rect());
    // Craft caps modal content against the physical viewport; reserve its
    // title band, padding and footer before budgeting the two scroll panes.
    let width = (view.width() * 0.94 - 30.0).clamp(300.0, 802.0);
    // Compact capped overlays reserve the shell/title band and footer before
    // sizing scroll panes. A button's un-clipped accessibility bounds alone
    // do not prove its paint/hit target is reachable on a small viewport.
    let body_height = if view.height() < 900.0 { view.height() * 0.86 - 120.0 } else { view.height() * 0.91 - 84.0 }.clamp(160.0, 604.0);
    let rail_width = if width < 650.0 { 146.0 } else { 140.0 };
    let mut accepted = false;
    let mut chosen_nav = None;
    let mut cancel_pressed = false;
    pho_ui::layout_components::Stack::new().show(ui, |ui, _cx| {
        Dialog::new(title)
            .pad(Pad::Control)
            .backdrop(pho_ui::runtime::overlay::Backdrop::None)
            .overlay(|overlay| {
                overlay.fit(pho_ui::contract::overlay::OverlayFit::ContentCapped(pho_ui::contract::overlay::ViewportShare::new(0.94, 0.94)))
            })
            .opened(Bind::bound(open))
            .show(ui, |ui, _cx| {
                ui.set_width(width);
                ui.set_max_width(width);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    egui::Frame::new().fill(tokens.options_inset).stroke(egui::Stroke::new(1.0, tokens.options_edge)).corner_radius(2.0).show(
                        ui,
                        |ui| {
                            ui.set_width(rail_width);
                            ui.set_max_width(rail_width);
                            egui::ScrollArea::vertical()
                                .id_salt("pho-docs-options-rail-scroll")
                                .max_height(body_height - 2.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                        for (index, (label, enabled, tooltip, _icon)) in nav.iter().enumerate() {
                                            let active = index == selected;
                                            let response = ui
                                                .push_id(("options-category", index), |ui| {
                                                    options_category(ui, tokens, label, active, *enabled, tooltip)
                                                })
                                                .inner;
                                            if response.clicked() && *enabled {
                                                chosen_nav = Some(index);
                                            }
                                        }
                                    });
                                });
                        },
                    );
                    let content_width = (width - rail_width - 16.0).max(100.0);
                    ui.vertical(|ui| {
                        ui.set_width(content_width);
                        ui.set_max_width(content_width);
                        egui::ScrollArea::vertical()
                            .id_salt(("pho-docs-office-options-scroll", selected))
                            .max_height(body_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_max_width(ui.available_width());
                                // The Word General rows are roughly 22–24
                                // points apart rather than the ribbon's spacing.
                                ui.spacing_mut().item_spacing.y = 4.0;
                                // The content uses the existing staged settings handlers.
                                // A narrower body wraps fields instead of growing the modal.
                                body(ui);
                                ui.add_space(theme::spacing::SM);
                            });
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        cancel_pressed = options_footer_button(ui, tokens, crate::i18n::t("Cancel"), false).clicked();
                        accepted = options_footer_button(ui, tokens, crate::i18n::t("OK"), true).clicked();
                    });
                });
            });
    });
    if let Some(index) = chosen_nav {
        let _ = on_nav(index);
    }
    // The local draft must never be published by a competing footer
    // acceptance in the same pass as a genuine dismissal.
    if cancel_pressed || !*open {
        return OptionsDialogOutcome::Cancelled;
    }
    if accepted {
        return OptionsDialogOutcome::Accepted;
    }
    OptionsDialogOutcome::Open
}

fn options_category(ui: &mut Ui, tokens: theme::Tokens, label: &str, selected: bool, enabled: bool, tooltip: &str) -> egui::Response {
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 29.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, label));
            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            let ink = if enabled { tokens.text_primary } else { tokens.options_disabled_ink };
            if enabled && (response.hovered() || response.is_pointer_button_down_on()) {
                painter.rect_filled(rect, 0.0, if response.is_pointer_button_down_on() { tokens.pressed } else { tokens.hover });
            } else if selected {
                painter.rect_filled(rect, 0.0, tokens.raised);
            }
            if selected {
                painter.rect_stroke(rect.shrink(0.5), 1.0, egui::Stroke::new(1.0, tokens.options_edge), egui::StrokeKind::Inside);
            }
            if enabled && response.has_focus() {
                painter.rect_stroke(rect.shrink(1.0), 1.0, egui::Stroke::new(2.0, tokens.options_focus), egui::StrokeKind::Inside);
            }
            // Labels use the exact full accessibility name and tooltip even at
            // small widths; text is allowed two lines for translated categories.
            let galley = painter.layout(label.to_owned(), egui::FontId::proportional(theme::font::LABEL), ink, (rect.width() - 16.0).max(1.0));
            painter.galley(egui::pos2(rect.left() + 8.0 - galley.rect.left(), rect.center().y - galley.rect.center().y), galley, ink);
            if response.gained_focus() {
                response.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
            }
            response
        })
        .inner;
    tip(response, enabled, tooltip)
}

/// The ordinary/default dialog roles are both outlined and text-only in
/// Word's Options footer. Neutral rest, distinct hover/press and focus.
fn options_footer_button(ui: &mut Ui, tokens: theme::Tokens, label: &str, default: bool) -> egui::Response {
    options_action_button(ui, tokens, label, 74.0, true, default)
}

/// Word's settings-local control roles are neutral bordered even in Black.
/// Other legacy dialogs retain their separate existing button palette.
pub(crate) fn options_action_button(ui: &mut Ui, tokens: theme::Tokens, label: &str, width: f32, enabled: bool, default: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let font = egui::FontId::proportional(theme::font::LABEL);
        let needed = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), tokens.text_primary).size().x + 14.0;
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width.max(needed), 24.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let fill = if !enabled {
            tokens.options_inset
        } else if response.is_pointer_button_down_on() {
            tokens.pressed
        } else if response.hovered() {
            tokens.hover
        } else {
            tokens.raised
        };
        let emphasized = enabled && (response.has_focus() || default);
        let edge = if !enabled {
            tokens.border
        } else if emphasized {
            tokens.options_focus
        } else {
            tokens.options_edge
        };
        ui.painter().rect(rect.shrink(0.5), 3.0, fill, egui::Stroke::new(if emphasized { 2.0 } else { 1.0 }, edge), egui::StrokeKind::Inside);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            font,
            if enabled { tokens.text_primary } else { tokens.options_disabled_ink },
        );
        response
    })
    .inner
}

/// A text-only rectangular Office dialog action. The width is a minimum
/// measured role and expands only for the actual localized label.
pub(crate) fn dialog_action_button(ui: &mut Ui, tokens: theme::Tokens, label: &str, width: f32, enabled: bool, default: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let font = egui::FontId::proportional(theme::font::LABEL);
        let needed = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), tokens.text_primary).size().x + 14.0;
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width.max(needed), 24.0), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let fill = if !enabled {
            tokens.frame
        } else if response.is_pointer_button_down_on() {
            tokens.pressed
        } else if response.hovered() {
            tokens.hover
        } else {
            tokens.raised
        };
        let edge = if enabled && response.has_focus() {
            tokens.focus_ring
        } else if enabled && default {
            tokens.text_secondary
        } else {
            tokens.border
        };
        ui.painter().rect(
            rect.shrink(0.5),
            3.0,
            fill,
            egui::Stroke::new(if enabled && response.has_focus() { 2.0 } else { 1.0 }, edge),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, font, if enabled { tokens.text_primary } else { tokens.text_secondary });
        response
    })
    .inner
}

/// Local form choice with a selected outline distinct from keyboard focus.
pub(crate) fn dialog_choice_button(ui: &mut Ui, tokens: theme::Tokens, label: &str, width: f32, selected: bool) -> egui::Response {
    let font = egui::FontId::proportional(theme::font::LABEL);
    let needed = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), tokens.text_primary).size().x + 14.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width.max(needed), 24.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let fill = if response.is_pointer_button_down_on() {
        tokens.pressed
    } else if response.hovered() {
        tokens.hover
    } else if selected {
        tokens.selected
    } else {
        tokens.raised
    };
    let edge = if response.has_focus() {
        tokens.focus_ring
    } else if selected {
        tokens.accent
    } else {
        tokens.border
    };
    ui.painter().rect(rect.shrink(0.5), 3.0, fill, egui::Stroke::new(if response.has_focus() { 2.0 } else { 1.0 }, edge), egui::StrokeKind::Inside);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, font, tokens.text_primary);
    if response.gained_focus() {
        response.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
    }
    response
}

/// Local immediate formatting action, rectangular dialog role with the
/// existing audited Fluent icon and its full localized accessible label.
pub(crate) fn dialog_icon_action_button(ui: &mut Ui, tokens: theme::Tokens, label: &str, icon: UiIcon) -> egui::Response {
    let font = egui::FontId::proportional(theme::font::LABEL);
    let text_width = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), tokens.text_primary).size().x;
    let (rect, response) = ui.allocate_exact_size(egui::vec2((text_width + 38.0).max(80.0), 24.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let fill = if response.is_pointer_button_down_on() {
        tokens.pressed
    } else if response.hovered() {
        tokens.hover
    } else {
        tokens.raised
    };
    let edge = if response.has_focus() { tokens.focus_ring } else { tokens.border };
    ui.painter().rect(rect.shrink(0.5), 3.0, fill, egui::Stroke::new(if response.has_focus() { 2.0 } else { 1.0 }, edge), egui::StrokeKind::Inside);
    let start = rect.center().x - (text_width + 20.0) / 2.0;
    let icon_rect = egui::Rect::from_center_size(egui::pos2(start + 8.0, rect.center().y), egui::vec2(16.0, 16.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(icon_rect).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
    child.set_clip_rect(icon_rect.intersect(ui.clip_rect()));
    let _ = Icon::new(crate::icons::spec(icon)).size(ControlSize::Sm).show(&mut child);
    ui.painter().text(egui::pos2(start + 20.0, rect.center().y), egui::Align2::LEFT_CENTER, label, font, tokens.text_primary);
    if response.gained_focus() {
        response.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
    }
    response
}

/// Small bounded spinner arrow. The audited chevron glyph is centered
/// in the actual 18×12 step hit; its accessible name describes the action.
pub(crate) fn dialog_spin_step(ui: &mut Ui, tokens: theme::Tokens, label: &str, icon: UiIcon, enabled: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(18.0, 12.0), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        let fill = if !enabled {
            tokens.frame
        } else if response.is_pointer_button_down_on() {
            tokens.pressed
        } else if response.hovered() {
            tokens.hover
        } else {
            tokens.raised
        };
        let edge = if enabled && response.has_focus() { tokens.focus_ring } else { tokens.border };
        ui.painter().rect(
            rect.shrink(0.5),
            0.0,
            fill,
            egui::Stroke::new(if enabled && response.has_focus() { 2.0 } else { 1.0 }, edge),
            egui::StrokeKind::Inside,
        );
        let glyph = egui::Rect::from_center_size(rect.center(), egui::vec2(14.0, 12.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(glyph).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
        child.set_clip_rect(glyph.intersect(ui.clip_rect()));
        let _ = Icon::new(crate::icons::spec(icon)).size(ControlSize::Sm).show(&mut child);
        response
    })
    .inner
    .on_hover_text(label)
}

/// Contiguous listbox rows in the Font dialog; preserve the real Button
/// focus/click route and selected state, not separate rounded pills.
pub(crate) fn font_list_choice(ui: &mut Ui, tokens: theme::Tokens, label: &str, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::click());
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let fill = if selected {
        tokens.accent
    } else if response.is_pointer_button_down_on() {
        tokens.pressed
    } else if response.hovered() {
        tokens.hover
    } else {
        tokens.raised
    };
    painter.rect_filled(rect, 0.0, fill);
    let ink = if selected { tokens.on_accent } else { tokens.text_primary };
    painter.text(
        egui::pos2(rect.left() + 5.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(theme::font::LABEL),
        ink,
    );
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            0.0,
            egui::Stroke::new(2.0, if selected { tokens.on_accent } else { tokens.focus_ring }),
            egui::StrokeKind::Inside,
        );
    }
    if response.gained_focus() {
        response.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
    }
    response.on_hover_text(label)
}

pub(crate) fn dialog_tab(ui: &mut Ui, tokens: theme::Tokens, label: &str, selected: bool, enabled: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let font = egui::FontId::proportional(theme::font::LABEL);
        let width = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), tokens.text_primary).size().x + 16.0;
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width.max(48.0), 24.0), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, label));
        let fill = if selected {
            tokens.raised
        } else if enabled && response.is_pointer_button_down_on() {
            tokens.pressed
        } else if enabled && response.hovered() {
            tokens.hover
        } else {
            tokens.frame
        };
        ui.painter().rect(rect, 1.0, fill, egui::Stroke::new(1.0, tokens.border), egui::StrokeKind::Inside);
        if enabled && response.has_focus() {
            ui.painter().rect_stroke(rect.shrink(1.0), 1.0, egui::Stroke::new(2.0, tokens.focus_ring), egui::StrokeKind::Inside);
        }
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, label, font, if enabled { tokens.text_primary } else { tokens.text_secondary });
        response
    })
    .inner
}

/// A compact label + optional icon used by status bars and inline metadata.
pub(crate) fn status_label(ui: &mut Ui, tokens: theme::Tokens, label: &str, tooltip: Option<&str>) -> egui::Response {
    let response = ui.label(RichText::new(label).size(theme::font::CAPTION).color(tokens.text_secondary));
    if let Some(tooltip) = tooltip { response.on_hover_text(tooltip) } else { response }
}

/// One actual Word-like recent document row. The primary target is the
/// row (name/path/date), and the pin is a distinct non-overlapping action.
pub(crate) fn recent_file_row(
    ui: &mut Ui,
    id: egui::Id,
    name: &str,
    folder: &str,
    full_path: &str,
    date: &str,
    pinned: Option<bool>,
) -> (bool, bool) {
    let tokens = theme::tokens(ui);
    let width = ui.available_width();
    let wide = width >= 560.0;
    let height = if wide { 54.0 } else { 64.0 };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let open_rect = egui::Rect::from_min_max(rect.min, egui::pos2(rect.right() - if pinned.is_some() { 40.0 } else { 0.0 }, rect.bottom()));
    let pin_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 20.0, rect.center().y), egui::vec2(32.0, 32.0));
    let open = ui.interact(open_rect, id, egui::Sense::click());
    let title = crate::i18n::tf("Open {name}", &[("name", name)]);
    open.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title.clone()));
    open.describe_for_accessibility(&format!("{full_path}\n{date}"));
    let mut pin = None;
    if let Some(is_pinned) = pinned {
        let response = ui.interact(pin_rect, id.with("pin"), egui::Sense::click());
        let label = crate::i18n::tf(if is_pinned { "Unpin {name}" } else { "Pin {name}" }, &[("name", name)]);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_pinned, label.clone()));
        let _ = ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_toggled(if is_pinned { egui::accesskit::Toggled::True } else { egui::accesskit::Toggled::False })
        });
        response.describe_for_accessibility(full_path);
        pin = Some((response, label, is_pinned));
    }
    let painter = ui.painter_at(rect);
    if open.is_pointer_button_down_on() {
        painter.rect_filled(rect, 0.0, tokens.pressed);
    } else if open.hovered() || pin.as_ref().is_some_and(|(r, _, _)| r.hovered()) {
        painter.rect_filled(rect, 0.0, tokens.hover);
    }
    if open.has_focus() {
        painter.rect_stroke(open_rect.shrink(0.5), 1.0, egui::Stroke::new(2.0, tokens.focus_ring), egui::StrokeKind::Inside);
    }
    let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.left() + 25.0, rect.center().y), egui::vec2(28.0, 28.0));
    let env = pho_ui::runtime::env::Env::of(ui);
    let spec = crate::icons::spec(UiIcon::File).color(pho_ui::style::StyleColor(tokens.text_primary));
    pho_ui::primitives::paint_icon(&ui.painter_at(icon_rect), &env.tokens, env.direction, icon_rect, &spec);
    let text_left = rect.left() + 54.0;
    let date_left = if wide { open_rect.right() - 128.0 } else { text_left };
    let text_right = if wide { date_left - 12.0 } else { open_rect.right() - 8.0 };
    let line = |text: &str, x: f32, y: f32, right: f32, size: f32, ink: egui::Color32| {
        let w = (right - x).max(1.0);
        let mut job = egui::text::LayoutJob::simple(text.to_owned(), egui::FontId::proportional(size), ink, w);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let clip = egui::Rect::from_min_max(egui::pos2(x, y), egui::pos2(right.max(x + 1.0), y + size + 5.0));
        painter.with_clip_rect(clip.intersect(ui.clip_rect())).galley(egui::pos2(x, y), galley, ink);
    };
    line(name, text_left, rect.top() + if wide { 8.0 } else { 5.0 }, text_right, theme::font::TITLE, tokens.text_primary);
    line(folder, text_left, rect.top() + if wide { 27.0 } else { 24.0 }, text_right, theme::font::CAPTION, tokens.text_secondary);
    line(
        date,
        date_left,
        if wide { rect.center().y - 7.0 } else { rect.top() + 41.0 },
        open_rect.right() - 8.0,
        theme::font::CAPTION,
        tokens.text_secondary,
    );
    painter.line_segment(
        [egui::pos2(rect.left(), rect.bottom() - 0.5), egui::pos2(rect.right(), rect.bottom() - 0.5)],
        egui::Stroke::new(1.0, tokens.divider),
    );
    let mut pinned_clicked = false;
    if let Some((response, label, is_pinned)) = pin {
        let fill = if response.is_pointer_button_down_on() {
            tokens.pressed
        } else if response.hovered() {
            tokens.hover
        } else if is_pinned {
            tokens.selected
        } else {
            tokens.raised
        };
        let edge = if response.has_focus() {
            tokens.focus_ring
        } else if is_pinned {
            tokens.accent_border
        } else {
            tokens.border
        };
        painter.rect(
            pin_rect.shrink(0.5),
            3.0,
            fill,
            egui::Stroke::new(if response.has_focus() { 2.0 } else { 1.0 }, edge),
            egui::StrokeKind::Inside,
        );
        let glyph_rect = egui::Rect::from_center_size(pin_rect.center(), egui::vec2(18.0, 18.0));
        let mut glyph =
            ui.new_child(egui::UiBuilder::new().max_rect(glyph_rect).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
        glyph.set_clip_rect(glyph_rect.intersect(ui.clip_rect()));
        let _ = Icon::new(crate::icons::spec(UiIcon::Pin)).size(ControlSize::Sm).show(&mut glyph);
        pinned_clicked = response.clicked();
        if response.gained_focus() {
            response.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
        }
        let _ = response.on_hover_text(label);
    }
    if open.gained_focus() {
        open.scroll_to_me_animation(Some(Align::Center), egui::style::ScrollAnimation::none());
    }
    let clicked = open.clicked() && !pinned_clicked;
    let _ = open.on_hover_text(full_path);
    (clicked, pinned_clicked)
}

/// Original local template thumbnail kinds for the Start/New gallery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TemplatePreview {
    Blank,
    Welcome,
    Spaced,
    Calendar,
    Contents,
    Resume,
    CoverLetter,
    Report,
}

/// Word-style template card with an original local paper thumbnail, title and selected/hover state.
pub(crate) fn template_card_preview(
    ui: &mut Ui,
    tokens: theme::Tokens,
    title: &str,
    tooltip: &str,
    card: (TemplatePreview, f32),
    id: egui::Id,
    selected: bool,
) -> egui::Response {
    let (preview, width) = card;
    let size = egui::vec2(width, theme::size::TEMPLATE_CARD_HEIGHT);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    // Stable card identity follows the template, not its adaptive row.
    let response = ui.interact(rect, id, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, title.to_owned()));
    let hovered = response.hovered();
    let focused = response.has_focus();
    let card_fill = if response.is_pointer_button_down_on() {
        tokens.pressed
    } else if selected {
        tokens.dashboard_selected
    } else if hovered {
        tokens.hover
    } else {
        tokens.frame
    };
    ui.painter().rect_filled(rect, theme::radius::SM, card_fill);
    ui.painter().rect_stroke(
        rect,
        theme::radius::SM,
        egui::Stroke::new(
            if focused || selected {
                2.0
            } else if hovered {
                1.0
            } else {
                0.0
            },
            if focused {
                tokens.focus_ring
            } else if selected {
                tokens.text_primary
            } else {
                tokens.dashboard_edge
            },
        ),
        egui::StrokeKind::Inside,
    );
    let thumb = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 60.0), egui::vec2(72.0, 96.0));
    let p = ui.painter();
    p.rect_filled(thumb, 0.0, tokens.page);
    p.rect_stroke(thumb, 0.0, egui::Stroke::new(1.0, tokens.border), egui::StrokeKind::Inside);
    let line = |y: f32, left: f32, right: f32, stroke: egui::Stroke| {
        p.line_segment(
            [
                egui::pos2(thumb.left() + thumb.width() * left, thumb.top() + thumb.height() * y),
                egui::pos2(thumb.left() + thumb.width() * right, thumb.top() + thumb.height() * y),
            ],
            stroke,
        );
    };
    let ink = egui::Stroke::new(1.0, tokens.text_secondary);
    let faint = egui::Stroke::new(1.0, tokens.divider);
    let accent = egui::Stroke::new(2.0, tokens.accent);
    match preview {
        TemplatePreview::Blank => {}
        TemplatePreview::Spaced => {
            for y in [0.28, 0.40, 0.52, 0.64, 0.76] {
                line(y, 0.16, 0.84, faint);
            }
        }
        TemplatePreview::Welcome => {
            line(0.20, 0.20, 0.76, ink);
            line(0.32, 0.20, 0.72, faint);
            line(0.42, 0.20, 0.68, faint);
            p.rect_filled(
                egui::Rect::from_min_max(egui::pos2(thumb.left(), thumb.bottom() - thumb.height() * 0.22), thumb.right_bottom()),
                0.0,
                tokens.accent,
            );
            let c = egui::pos2(thumb.center().x, thumb.bottom() - thumb.height() * 0.11);
            p.circle_filled(c, 7.0, tokens.raised);
            p.circle_stroke(c, 7.0, egui::Stroke::new(1.0, tokens.accent));
        }
        TemplatePreview::Calendar => {
            p.rect_filled(
                egui::Rect::from_min_max(thumb.left_top(), egui::pos2(thumb.right(), thumb.top() + thumb.height() * 0.20)),
                0.0,
                tokens.accent,
            );
            for row in 0..4 {
                for col in 0..5 {
                    let x = thumb.left() + thumb.width() * (0.14 + 0.169 * col as f32);
                    let y = thumb.top() + thumb.height() * (0.32 + 0.15 * row as f32);
                    p.rect_filled(
                        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(thumb.width() * 0.12, thumb.height() * 0.075)),
                        1.0,
                        tokens.raised,
                    );
                    p.rect_stroke(
                        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(thumb.width() * 0.12, thumb.height() * 0.075)),
                        1.0,
                        egui::Stroke::new(0.6, tokens.divider),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        TemplatePreview::Contents => {
            line(0.18, 0.18, 0.56, accent);
            for y in [0.32, 0.45, 0.58, 0.71] {
                line(y, 0.18, 0.72, faint);
            }
            p.rect_filled(
                egui::Rect::from_min_max(egui::pos2(thumb.left(), thumb.bottom() - thumb.height() * 0.15), thumb.right_bottom()),
                0.0,
                tokens.accent,
            );
        }
        TemplatePreview::Resume => {
            p.rect_filled(egui::Rect::from_min_max(thumb.min, egui::pos2(thumb.left() + thumb.width() * 0.30, thumb.bottom())), 0.0, tokens.selected);
            line(0.14, 0.38, 0.82, accent);
            for y in [0.30, 0.40, 0.55, 0.65, 0.78] {
                line(y, 0.38, 0.80, ink);
                line(y + 0.04, 0.38, 0.72, faint);
            }
        }
        TemplatePreview::CoverLetter => {
            p.rect_stroke(
                egui::Rect::from_min_max(egui::pos2(thumb.left(), thumb.top()), thumb.right_bottom()).shrink(5.0),
                0.0,
                egui::Stroke::new(1.0, tokens.accent),
                egui::StrokeKind::Inside,
            );
            line(0.22, 0.22, 0.70, accent);
            for y in [0.38, 0.50, 0.62, 0.74] {
                line(y, 0.20, 0.80, faint);
            }
        }
        TemplatePreview::Report => {
            p.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(thumb.left() + thumb.width() * 0.14, thumb.top() + thumb.height() * 0.20),
                    egui::pos2(thumb.left() + thumb.width() * 0.44, thumb.top() + thumb.height() * 0.54),
                ),
                2.0,
                tokens.selected,
            );
            p.rect_stroke(
                egui::Rect::from_min_max(
                    egui::pos2(thumb.left() + thumb.width() * 0.14, thumb.top() + thumb.height() * 0.20),
                    egui::pos2(thumb.left() + thumb.width() * 0.44, thumb.top() + thumb.height() * 0.54),
                ),
                2.0,
                egui::Stroke::new(1.0, tokens.accent),
                egui::StrokeKind::Inside,
            );
            line(0.20, 0.54, 0.86, ink);
            line(0.32, 0.54, 0.82, faint);
            line(0.64, 0.16, 0.84, ink);
            line(0.76, 0.16, 0.78, faint);
        }
    }
    // Localized names retain a full accessible/tooltip label. The painted
    // caption wraps to at most two centered lines within its own card.
    let label_rect = egui::Rect::from_min_max(egui::pos2(rect.left() + 4.0, rect.top() + 111.0), egui::pos2(rect.right() - 4.0, rect.bottom() - 4.0));
    let mut job =
        egui::text::LayoutJob::simple(title.to_owned(), egui::FontId::proportional(theme::font::LABEL), tokens.text_primary, label_rect.width());
    job.halign = Align::Center;
    job.wrap.max_rows = 2;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    // A centered LayoutJob has a signed galley origin; center its
    // actual rect rather than subtracting half its positive size.
    let origin = label_rect.center() - galley.rect.center().to_vec2();
    ui.painter().with_clip_rect(label_rect.intersect(ui.clip_rect())).galley(origin, galley, tokens.text_primary);
    response.on_hover_text(format!("{title}\n{tooltip}"))
}

/// A pill chip used for Backstage Recent/Favorites/Shared filters.
pub(crate) fn chip(ui: &mut Ui, tokens: theme::Tokens, label: &str, active: bool, enabled: bool, tooltip: &str) -> bool {
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            let font = egui::FontId::proportional(theme::font::TITLE);
            let needed = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), tokens.text_primary).size().x + 24.0;
            let (rect, response) = ui.allocate_exact_size(egui::vec2((if active { 82.0_f32 } else { 74.0 }).max(needed), 32.0), egui::Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, active, label));
            let fill = if !enabled {
                tokens.frame
            } else if active && response.is_pointer_button_down_on() {
                tokens.accent.gamma_multiply(0.82)
            } else if active && response.hovered() {
                tokens.accent.gamma_multiply(0.92)
            } else if active {
                tokens.accent
            } else if response.is_pointer_button_down_on() {
                tokens.pressed
            } else if response.hovered() {
                tokens.hover
            } else {
                tokens.raised
            };
            let edge = if enabled && response.has_focus() {
                tokens.focus_ring
            } else if active {
                tokens.accent
            } else {
                tokens.border
            };
            ui.painter().rect(
                rect.shrink(0.5),
                16.0,
                fill,
                egui::Stroke::new(if enabled && response.has_focus() { 2.0 } else { 1.0 }, edge),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                label,
                font,
                if !enabled {
                    tokens.text_secondary
                } else if active {
                    tokens.on_accent
                } else {
                    tokens.text_primary
                },
            );
            response
        })
        .inner;
    let clicked = response.clicked();
    let _ = tip(response, enabled, tooltip);
    clicked
}

/// Opt-in for existing fixed-height Office text roles. The native TextEdit
/// aligns actual text, placeholder and caret together; IDs, frame, margins,
/// width, input and dispatch ownership remain with the caller.
pub(crate) fn centered_singleline(text: &mut dyn egui::TextBuffer) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).align(egui::Align2::LEFT_CENTER)
}

/// Dashboard-only exact-width centered file search with stable TextEdit
/// identity and visible focus/hover border. Its icon is passive.
pub(crate) fn dashboard_search_field(ui: &mut Ui, tokens: theme::Tokens, query: &mut String, hint: &str, width: f32, id: egui::Id) -> egui::Response {
    let (rect, outer) = ui.allocate_exact_size(egui::vec2(width, 32.0), egui::Sense::click());
    ui.painter().rect_filled(rect, 4.0, tokens.raised);
    let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.left() + 16.0, rect.center().y), egui::vec2(18.0, 18.0));
    let mut glyph = ui.new_child(egui::UiBuilder::new().max_rect(icon_rect).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
    glyph.set_clip_rect(icon_rect.intersect(ui.clip_rect()));
    let _ = Icon::new(crate::icons::spec(UiIcon::Search)).size(ControlSize::Sm).show(&mut glyph);
    let field = egui::Rect::from_min_max(egui::pos2(rect.left() + 30.0, rect.top() + 2.0), egui::pos2(rect.right() - 5.0, rect.bottom() - 2.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field).layout(Layout::top_down(Align::Min)));
    child.set_clip_rect(field.intersect(ui.clip_rect()));
    let edit = egui::TextEdit::singleline(query).id(id).frame(egui::Frame::NONE).desired_width(field.width()).hint_text(hint);
    let response = child.add_sized(field.size(), edit.align(egui::Align2::LEFT_CENTER));
    if outer.clicked() {
        response.request_focus();
    }
    let _ = ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(hint.to_owned()));
    let edge = if response.has_focus() {
        tokens.focus_ring
    } else if outer.hovered() || response.hovered() {
        tokens.accent_border
    } else {
        tokens.border
    };
    ui.painter().rect_stroke(rect.shrink(0.5), 4.0, egui::Stroke::new(if response.has_focus() { 2.0 } else { 1.0 }, edge), egui::StrokeKind::Inside);
    response
}

/// Navigation search field: measured 24-point rectangular editing role,
/// with the existing actual TextEdit identity and passive right search glyph.
/// File search retains its larger leading-glyph treatment.
pub(crate) fn navigation_search_field(
    ui: &mut Ui,
    tokens: theme::Tokens,
    query: &mut String,
    hint: &str,
    width: f32,
    id: egui::Id,
) -> egui::Response {
    let (rect, outer) = ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::click());
    ui.painter().rect_filled(rect, 0.0, tokens.raised);
    let icon_rect = egui::Rect::from_center_size(egui::pos2(rect.right() - 12.0, rect.center().y), egui::vec2(16.0, 16.0));
    let mut glyph = ui.new_child(egui::UiBuilder::new().max_rect(icon_rect).layout(Layout::centered_and_justified(egui::Direction::LeftToRight)));
    glyph.set_clip_rect(icon_rect.intersect(ui.clip_rect()));
    let _ = Icon::new(crate::icons::spec(UiIcon::Search)).size(ControlSize::Sm).show(&mut glyph);
    let field = egui::Rect::from_min_max(rect.min + egui::vec2(5.0, 2.0), rect.max - egui::vec2(24.0, 2.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field).layout(Layout::top_down(Align::Min)));
    child.set_clip_rect(field.intersect(ui.clip_rect()));
    child.spacing_mut().interact_size.y = 20.0;
    let response = child.add_sized(
        field.size(),
        egui::TextEdit::singleline(query)
            .id(id)
            .frame(egui::Frame::NONE)
            .font(egui::FontId::proportional(theme::font::LABEL))
            .desired_width(field.width())
            .margin(egui::Margin::symmetric(0, 1))
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(hint),
    );
    if ui.is_enabled() && outer.clicked() {
        response.request_focus();
    }
    let _ = ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(hint.to_owned()));
    let edge = if response.has_focus() {
        tokens.focus_ring
    } else if outer.hovered() || response.hovered() {
        tokens.accent_border
    } else {
        tokens.options_edge
    };
    ui.painter().rect_stroke(rect.shrink(0.5), 0.0, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    response
}

/// A stacked icon-above-label rail item used by the Start/Home rail (narrow rail).
pub(crate) fn rail_item_stacked(
    ui: &mut Ui,
    tokens: theme::Tokens,
    label: &'static str,
    icon: UiIcon,
    selected: bool,
    enabled: bool,
    tooltip: &str,
) -> bool {
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 56.0), egui::Sense::click());
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, r.enabled(), selected, label));
            let painter = ui.painter_at(rect);
            if r.enabled() && (r.hovered() || r.is_pointer_button_down_on()) {
                painter.rect_filled(rect, 0.0, if r.is_pointer_button_down_on() { tokens.pressed } else { tokens.hover });
            }
            if selected {
                painter.rect_filled(
                    egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + 2.0), egui::pos2(rect.left() + 2.0, rect.bottom() - 2.0)),
                    0.0,
                    tokens.accent,
                );
            }
            if r.enabled() && r.has_focus() {
                painter.rect_stroke(rect.shrink(1.0), 0.0, egui::Stroke::new(2.0, tokens.focus_ring), egui::StrokeKind::Inside);
            }
            let ink = if !r.enabled() {
                tokens.text_secondary.gamma_multiply(0.6)
            } else if selected {
                tokens.accent_text
            } else {
                tokens.text_primary
            };
            // Keep the actual 56pt row and action identity. A localized
            // label wider than the narrow rail uses two centered words rather
            // than an ellipsis, without changing typography anywhere else.
            let label_width = (rect.width() - 6.0).max(1.0);
            let single = ui.painter().layout_no_wrap(label.to_owned(), egui::FontId::proportional(theme::font::LABEL), ink);
            let wrapped = single.size().x > label_width;
            let glyph_y = if wrapped { 16.0 } else { 19.0 };
            let glyph = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + glyph_y), egui::Vec2::splat(24.0));
            let env = pho_ui::runtime::env::Env::of(ui);
            let spec = crate::icons::spec(icon).color(pho_ui::style::StyleColor(ink));
            pho_ui::primitives::paint_icon(&ui.painter_at(glyph), &env.tokens, env.direction, glyph, &spec);
            let caption = egui::Rect::from_min_max(
                egui::pos2(rect.left() + 3.0, rect.top() + if wrapped { 29.0 } else { 34.0 }),
                egui::pos2(rect.right() - 3.0, rect.bottom()),
            );
            let galley = if wrapped {
                let wrap = |size| {
                    let mut job = egui::text::LayoutJob::simple(label.to_owned(), egui::FontId::proportional(size), ink, label_width);
                    job.halign = Align::Center;
                    job.wrap.max_rows = 2;
                    ui.fonts_mut(|f| f.layout_job(job))
                };
                let two_lines = wrap(theme::font::CAPTION);
                if two_lines.size().y > caption.height() { wrap(theme::font::CAPTION - 0.5) } else { two_lines }
            } else {
                single
            };
            painter.with_clip_rect(caption.intersect(ui.clip_rect())).galley(caption.center() - galley.rect.center().to_vec2(), galley, ink);
            r
        })
        .inner;
    let clicked = response.clicked();
    let _ = tip(response, enabled, tooltip);
    clicked
}

/// Section heading used by Options and settings-like panes.
pub(crate) fn section_heading(ui: &mut Ui, tokens: theme::Tokens, label: &str) {
    ui.label(RichText::new(label).strong().size(theme::font::LABEL).color(tokens.text_primary));
}

/// A disabled checkbox with a truthful reason tooltip (placeholders and non-configurable options).
pub(crate) fn disabled_checkbox(ui: &mut Ui, checked: bool, label: &str, reason: &str) {
    let shown = ui.add_enabled_ui(false, |ui| {
        pho_ui::choice::Checkbox::new(Bind::given(checked)).label(label.to_owned()).id_salt(("pho-docs-disabled-option", label)).show(ui)
    });
    let _ = disabled_tip(shown.response, reason);
}

/// Action requested by a press/drag/double-click on an integrated titlebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TitleBarAction {
    None,
    Drag,
    ToggleMaximize,
}

fn titlebar_pointer_on_control(ui: &Ui, rect: egui::Rect) -> bool {
    let Some(pos) = ui.input(|input| input.pointer.press_origin().or(input.pointer.interact_pos())) else { return false };
    ui.ctx().interactive_rects_last_pass().into_iter().any(|other| other != rect && rect.contains_rect(other) && other.contains(pos))
}

/// Registers the titlebar drag/double-click region; controls added afterwards stay clickable on top.
pub(crate) fn titlebar_action(ui: &mut Ui, rect: egui::Rect, id_salt: &'static str) -> TitleBarAction {
    let response = ui.interact(rect, ui.make_persistent_id(("pho-docs-titlebar", id_salt)), egui::Sense::click_and_drag());
    if titlebar_pointer_on_control(ui, rect) {
        return TitleBarAction::None;
    }
    if response.drag_started_by(egui::PointerButton::Primary) {
        TitleBarAction::Drag
    } else if response.double_clicked_by(egui::PointerButton::Primary) {
        TitleBarAction::ToggleMaximize
    } else {
        TitleBarAction::None
    }
}

/// Sends the requested integrated-titlebar command to the root or a document viewport.
pub(crate) fn apply_titlebar_action(ctx: &egui::Context, viewport: Option<egui::ViewportId>, action: TitleBarAction, maximized: bool) {
    let command = match action {
        TitleBarAction::None => return,
        TitleBarAction::Drag => egui::ViewportCommand::StartDrag,
        TitleBarAction::ToggleMaximize => egui::ViewportCommand::Maximized(!maximized),
    };
    match viewport {
        Some(viewport) => ctx.send_viewport_cmd_to(viewport, command),
        None => ctx.send_viewport_cmd(command),
    }
}

/// Resize direction for a pointer position on a window's outer edge/corner band.
#[cfg(test)]
pub(crate) fn resize_direction_at(pos: egui::Pos2, rect: egui::Rect, grip: f32) -> Option<egui::ResizeDirection> {
    if !rect.contains(pos) {
        return None;
    }
    let left = pos.x <= rect.left() + grip;
    let right = pos.x >= rect.right() - grip;
    let top = pos.y <= rect.top() + grip;
    let bottom = pos.y >= rect.bottom() - grip;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(egui::ResizeDirection::NorthWest),
        (_, true, true, _) => Some(egui::ResizeDirection::NorthEast),
        (true, _, _, true) => Some(egui::ResizeDirection::SouthWest),
        (_, true, _, true) => Some(egui::ResizeDirection::SouthEast),
        (true, _, _, _) => Some(egui::ResizeDirection::West),
        (_, true, _, _) => Some(egui::ResizeDirection::East),
        (_, _, true, _) => Some(egui::ResizeDirection::North),
        (_, _, _, true) => Some(egui::ResizeDirection::South),
        _ => None,
    }
}

/// The eight 5 px edge/corner strips around `rect`.
fn resize_strips(rect: egui::Rect, grip: f32) -> [(egui::Rect, egui::ResizeDirection, egui::CursorIcon); 8] {
    [
        (
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.top() + grip), egui::pos2(rect.left() + grip, rect.bottom() - grip)),
            egui::ResizeDirection::West,
            egui::CursorIcon::ResizeHorizontal,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(rect.right() - grip, rect.top() + grip), egui::pos2(rect.right(), rect.bottom() - grip)),
            egui::ResizeDirection::East,
            egui::CursorIcon::ResizeHorizontal,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(rect.left() + grip, rect.top()), egui::pos2(rect.right() - grip, rect.top() + grip)),
            egui::ResizeDirection::North,
            egui::CursorIcon::ResizeVertical,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(rect.left() + grip, rect.bottom() - grip), egui::pos2(rect.right() - grip, rect.bottom())),
            egui::ResizeDirection::South,
            egui::CursorIcon::ResizeVertical,
        ),
        (
            egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.left() + grip, rect.top() + grip)),
            egui::ResizeDirection::NorthWest,
            egui::CursorIcon::ResizeNwSe,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(rect.right() - grip, rect.top()), egui::pos2(rect.right(), rect.top() + grip)),
            egui::ResizeDirection::NorthEast,
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - grip), egui::pos2(rect.left() + grip, rect.bottom())),
            egui::ResizeDirection::SouthWest,
            egui::CursorIcon::ResizeNeSw,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(rect.right() - grip, rect.bottom() - grip), rect.right_bottom()),
            egui::ResizeDirection::SouthEast,
            egui::CursorIcon::ResizeNwSe,
        ),
    ]
}

fn subtract_interval(segments: Vec<(f32, f32)>, cut: (f32, f32)) -> Vec<(f32, f32)> {
    if cut.1 <= cut.0 {
        return segments;
    }
    let mut out = Vec::with_capacity(segments.len() + 1);
    for (start, end) in segments {
        if cut.1 <= start || cut.0 >= end {
            out.push((start, end));
        } else {
            if cut.0 > start {
                out.push((start, cut.0));
            }
            if cut.1 < end {
                out.push((cut.1, end));
            }
        }
    }
    out
}

fn same_rect(a: egui::Rect, b: egui::Rect) -> bool {
    (a.min - b.min).length() < 0.01 && (a.max - b.max).length() < 0.01
}

/// Invisible 5 px edge/corner hit zones for an integrated (decoration-less) viewport.
/// Strip segments overlapping interactive widgets from the previous pass (scrollbars, status controls)
/// are cut out so those controls keep their clicks/drags.
pub(crate) fn resize_zones(ctx: &egui::Context, viewport: Option<egui::ViewportId>, name: &'static str, integrated: bool) {
    if !integrated {
        return;
    }
    let area_id = egui::Id::unique(("pho-docs-resize-area", name, viewport));
    let own_key = egui::Id::unique(("pho-docs-resize-own", name, viewport));
    egui::Area::new(area_id).order(egui::Order::Foreground).fixed_pos(egui::Pos2::ZERO).default_size(egui::vec2(0.0, 0.0)).show(ctx, |ui| {
        let rect = ctx.input(|input| input.viewport_rect());
        let grip = 5.0;
        let strips = resize_strips(rect, grip);
        let own: Vec<egui::Rect> = strips.iter().map(|(strip, _, _)| *strip).collect();
        let previous_own: Vec<egui::Rect> = ctx
            .data(|data| data.get_temp::<Vec<[f32; 4]>>(own_key))
            .unwrap_or_default()
            .into_iter()
            .map(|[min_x, min_y, max_x, max_y]| egui::Rect::from_min_max(egui::pos2(min_x, min_y), egui::pos2(max_x, max_y)))
            .collect();
        let blockers: Vec<egui::Rect> = ctx
            .interactive_rects_last_pass()
            .into_iter()
            .filter(|other| {
                other.width() > 0.0
                    && other.height() > 0.0
                    && !own.iter().any(|strip| same_rect(*strip, *other))
                    && !previous_own.iter().any(|mine| same_rect(*mine, *other))
            })
            .collect();
        let mut current_own: Vec<[f32; 4]> = Vec::new();
        let remember = |rect: egui::Rect, current_own: &mut Vec<[f32; 4]>| {
            current_own.push([rect.min.x, rect.min.y, rect.max.x, rect.max.y]);
        };
        let send_resize = |direction: egui::ResizeDirection| {
            let command = egui::ViewportCommand::BeginResize(direction);
            match viewport {
                Some(viewport) => ctx.send_viewport_cmd_to(viewport, command),
                None => ctx.send_viewport_cmd(command),
            }
        };
        for (index, (strip, direction, cursor)) in strips.into_iter().enumerate() {
            if strip.width() <= 0.0 || strip.height() <= 0.0 {
                continue;
            }
            let corner = matches!(
                direction,
                egui::ResizeDirection::NorthWest
                    | egui::ResizeDirection::NorthEast
                    | egui::ResizeDirection::SouthWest
                    | egui::ResizeDirection::SouthEast
            );
            if corner {
                if blockers.iter().any(|blocker| blocker.intersects(strip)) {
                    continue;
                }
                remember(strip, &mut current_own);
                let response = ui.interact(strip, ui.make_persistent_id(("pho-docs-resize", name, index)), egui::Sense::drag());
                if response.hovered() {
                    ctx.set_cursor_icon(cursor);
                }
                if response.drag_started_by(egui::PointerButton::Primary) {
                    send_resize(direction);
                }
                continue;
            }
            let vertical = matches!(direction, egui::ResizeDirection::West | egui::ResizeDirection::East);
            let mut segments = vec![if vertical { (strip.top(), strip.bottom()) } else { (strip.left(), strip.right()) }];
            for blocker in blockers.iter().filter(|blocker| blocker.intersects(strip)) {
                let cut = if vertical { (blocker.top(), blocker.bottom()) } else { (blocker.left(), blocker.right()) };
                segments = subtract_interval(segments, cut);
            }
            for (part, (start, end)) in segments.into_iter().enumerate() {
                if end - start <= 0.5 {
                    continue;
                }
                let segment = if vertical {
                    egui::Rect::from_min_max(egui::pos2(strip.left(), start), egui::pos2(strip.right(), end))
                } else {
                    egui::Rect::from_min_max(egui::pos2(start, strip.top()), egui::pos2(end, strip.bottom()))
                };
                remember(segment, &mut current_own);
                let response = ui.interact(segment, ui.make_persistent_id(("pho-docs-resize", name, index, part)), egui::Sense::drag());
                if response.hovered() {
                    ctx.set_cursor_icon(cursor);
                }
                if response.drag_started_by(egui::PointerButton::Primary) {
                    send_resize(direction);
                }
            }
        }
        ctx.data_mut(|data| data.insert_temp(own_key, current_own));
    });
}

/// Titlebar drag strip + caption buttons above a craft-ui modal layer (Order::Tooltip is above Foreground).
pub(crate) fn modal_titlebar_overlay(ctx: &egui::Context, viewport: Option<egui::ViewportId>, name: &'static str) {
    modal_titlebar_overlay_with(ctx, viewport, name, app_captions(ctx));
}

fn modal_titlebar_overlay_with(
    ctx: &egui::Context,
    viewport: Option<egui::ViewportId>,
    name: &'static str,
    captions: Option<(Captions, CaptionPlan)>,
) {
    let maximized = ctx.input(|input| input.viewport().maximized.unwrap_or(false));
    let screen = ctx.input(|input| input.viewport_rect());
    let bar = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(screen.width(), theme::size::TOP_BAR));
    egui::Area::new(egui::Id::unique(("pho-docs-modal-titlebar-area", name)))
        .order(egui::Order::Tooltip)
        .fixed_pos(egui::Pos2::ZERO)
        .default_size(bar.size())
        .show(ctx, |ui| {
            // Keep the Area rect on the titlebar so egui layer hit-testing (and craft parts) sees it.
            let _ = ui.allocate_rect(bar, egui::Sense::hover());
            ui.set_clip_rect(bar);
            let action = titlebar_action(ui, bar, "modal");
            if let Some((captions, plan)) = &captions {
                let left_width = plan.left_width();
                if left_width > 0.0 && !plan.left().is_empty() {
                    let left_rect =
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2((left_width + 2.0).min(screen.width()), theme::size::TOP_BAR));
                    let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect).layout(Layout::left_to_right(Align::Center)));
                    left_ui.set_clip_rect(left_rect.intersect(ui.clip_rect()));
                    caption_buttons_for(&mut left_ui, captions, plan, CaptionSide::Left, viewport, maximized);
                }
                let right_width = plan.right_width();
                if right_width > 0.0 && !plan.right().is_empty() {
                    let right_rect = egui::Rect::from_min_max(
                        egui::pos2((screen.width() - right_width - 2.0).max(0.0), 0.0),
                        egui::pos2(screen.width(), theme::size::TOP_BAR),
                    );
                    let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right_rect).layout(Layout::right_to_left(Align::Center)));
                    right_ui.set_clip_rect(right_rect.intersect(ui.clip_rect()));
                    caption_buttons_for(&mut right_ui, captions, plan, CaptionSide::Right, viewport, maximized);
                }
            }
            apply_titlebar_action(ctx, viewport, action, maximized);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, ViewportCommand, ViewportId};

    fn pointer(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    fn run(ctx: &egui::Context, events: Vec<Event>, time: f64, mut body: impl FnMut(&mut Ui)) -> egui::FullOutput {
        let input =
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0))), events, time: Some(time), ..Default::default() };
        ctx.run_ui(input, |ui| body(ui))
    }

    #[test]
    fn every_ribbon_caption_role_centers_actual_natural_text() {
        for (lang, theme_name) in [("en", "white"), ("vi", "black")] {
            assert!(crate::i18n::set_language(lang));
            for scale in [1.0, 1.25] {
                let ctx = egui::Context::default();
                ctx.set_pixels_per_point(scale);
                let tokens = theme::Tokens::from_theme(theme::ThemeChoice::from_preference(Some(theme_name)), true, theme_name == "black");
                for (n, group) in crate::commands::RIBBON_GROUPS.iter().enumerate() {
                    let label = crate::i18n::t(group.label);
                    for role in [0, 1, 2, 3] {
                        let centered = matches!(role, 1 | 2);
                        let scope = egui::Id::unique(("caption-test", n, role));
                        let layout = match role {
                            0 => None,
                            1 => Some(RibbonGroupLayout::Centered),
                            2 => Some(RibbonGroupLayout::BalancedParagraph(scope)),
                            _ => Some(RibbonGroupLayout::DenseFont(scope)),
                        };
                        let launch = matches!(group.label, "Font" | "Paragraph").then_some(("▾", "Dialog"));
                        let mut receipt = None;
                        let mut frame = |time| {
                            run(&ctx, vec![], time, |ui| {
                                receipt = Some(ribbon_group_with_launcher_layout(
                                    ui,
                                    tokens,
                                    label,
                                    |ui| {
                                        let _ = ui.allocate_exact_size(egui::vec2(if centered { 84.0 } else { 44.0 }, 48.0), egui::Sense::hover());
                                    },
                                    launch,
                                    layout,
                                ));
                            })
                        };
                        let base = 1.0 + n as f64 * 1.0 + f64::from(role) * 0.2;
                        // A changed width has a previous-pass response for one
                        // frame. Settle the same actual layout before comparing
                        // the response rectangle and the newly painted text.
                        let mut warm = frame(base);
                        warm.textures_delta.clear();
                        let mut output = frame(base + 0.1);
                        output.textures_delta.clear();
                        let receipt = receipt.unwrap_or_else(|| panic!("actual group"));
                        let shape = output
                            .shapes
                            .iter()
                            .find_map(|shape| match &shape.shape {
                                egui::Shape::Text(text) if text.galley.text() == label => Some(text),
                                _ => None,
                            })
                            .unwrap_or_else(|| panic!("actual caption {label}"));
                        let center = shape.pos.x + shape.galley.size().x / 2.0;
                        assert!((center - receipt.rect.center().x).abs() <= 1.0, "{label}: center {center} vs {:?}", receipt.rect);
                        assert_eq!(receipt.balanced_caption.is_some(), centered);
                        assert_eq!(receipt.legacy_caption.is_some(), !centered);
                        if let Some(launcher) = receipt.launcher {
                            let hit = ctx.read_response(launcher).unwrap_or_else(|| panic!("actual launcher")).rect;
                            assert!(
                                shape.pos.x + shape.galley.size().x < hit.left(),
                                "caption touches launcher {label}: caption {:?} size {:?} hit {hit:?} group {:?}",
                                shape.pos,
                                shape.galley.size(),
                                receipt.rect
                            );
                        }
                    }
                }
            }
        }
        assert!(crate::i18n::set_language("en"));
    }

    #[test]
    fn options_footer_actual_painted_button_role_states() {
        for (choice, default) in
            [theme::ThemeChoice::White, theme::ThemeChoice::Black].into_iter().flat_map(|choice| [true, false].map(|default| (choice, default)))
        {
            let ctx = egui::Context::default();
            let tokens = theme::Tokens::from_theme(choice, true, false);
            let mut time = 0.0;
            let mut frame = |events: Vec<Event>, focus: bool| {
                time += 0.1;
                let mut rect = Rect::NOTHING;
                let mut id = egui::Id::NULL;
                let mut clicked = false;
                let mut output = run(&ctx, events, time, |ui| {
                    let response = options_footer_button(ui, tokens, if default { "OK" } else { "Cancel" }, default);
                    rect = response.rect;
                    id = response.id;
                    clicked = response.clicked();
                    if focus {
                        response.request_focus();
                    }
                });
                let shape = output
                    .shapes
                    .iter()
                    .find_map(|clipped| {
                        if let egui::Shape::Rect(r) = &clipped.shape
                            && r.rect == rect.shrink(0.5)
                        {
                            Some(r.clone())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| panic!("painted button rect"));
                output.textures_delta.clear();
                (rect, id, shape, clicked)
            };
            let (rect, _, normal, clicked) = frame(vec![], false);
            assert!(!clicked);
            assert_eq!(normal.corner_radius, egui::CornerRadius::same(3));
            assert_eq!(normal.fill, tokens.raised);
            assert_eq!(normal.stroke, if default { egui::Stroke::new(2., tokens.options_focus) } else { egui::Stroke::new(1., tokens.options_edge) });
            let (_, _, hover, _) = frame(vec![Event::PointerMoved(rect.center())], false);
            assert_eq!(hover.fill, tokens.hover);
            let (_, _, pressed, activated) = frame(vec![pointer(rect.center(), true)], false);
            assert_eq!(pressed.fill, tokens.pressed);
            assert!(!activated);
            let (_, _, _, clicked) = frame(vec![pointer(rect.center(), false)], false);
            assert!(clicked);
            let _ = frame(vec![Event::PointerGone], true);
            let (_, _, focus, _) = frame(vec![], false);
            assert_eq!(focus.stroke, egui::Stroke::new(2., tokens.options_focus));
        }
    }

    #[test]
    fn font_list_actual_painted_selected_hover_pressed_and_focus() {
        let ctx = egui::Context::default();
        let tokens = theme::dialog_tokens();
        let mut time = 0.;
        let mut frame = |events: Vec<Event>, selected: bool, focus: bool| {
            time += 0.1;
            let mut rect = Rect::NOTHING;
            let mut output = run(&ctx, events, time, |ui| {
                ui.set_width(180.);
                let response = font_list_choice(ui, tokens, "Regular", selected);
                rect = response.rect;
                if focus {
                    response.request_focus();
                }
            });
            let shapes: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|clip| {
                    if let egui::Shape::Rect(r) = &clip.shape
                        && (r.rect == rect || r.rect == rect.shrink(1.0))
                    {
                        Some(r.clone())
                    } else {
                        None
                    }
                })
                .collect();
            output.textures_delta.clear();
            (rect, shapes)
        };
        let (rect, shapes) = frame(vec![], false, false);
        assert!(shapes.iter().any(|r| r.rect == rect && r.fill == tokens.raised));
        let (_, shapes) = frame(vec![Event::PointerMoved(rect.center())], false, false);
        assert!(shapes.iter().any(|r| r.fill == tokens.hover));
        let (_, shapes) = frame(vec![pointer(rect.center(), true)], false, false);
        assert!(shapes.iter().any(|r| r.fill == tokens.pressed));
        let _ = frame(vec![pointer(rect.center(), false), Event::PointerGone], true, true);
        let (_, shapes) = frame(vec![], true, false);
        assert!(shapes.iter().any(|r| r.fill == tokens.accent && r.corner_radius == egui::CornerRadius::ZERO));
        assert!(shapes.iter().any(|r| r.stroke == egui::Stroke::new(2., tokens.on_accent)));
    }

    #[test]
    fn paragraph_choice_actual_paint_states() {
        let ctx = egui::Context::default();
        let tokens = theme::dialog_tokens();
        let mut time = 0.;
        let mut frame = |events: Vec<Event>, selected: bool, focus: bool| {
            time += 0.1;
            let mut rect = Rect::NOTHING;
            let mut output = run(&ctx, events, time, |ui| {
                let response = dialog_choice_button(ui, tokens, "Left", 92., selected);
                rect = response.rect;
                if focus {
                    response.request_focus();
                }
            });
            let shape = output
                .shapes
                .iter()
                .find_map(|clipped| {
                    if let egui::Shape::Rect(r) = &clipped.shape
                        && r.rect == rect.shrink(0.5)
                    {
                        Some(r.clone())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| panic!("actual choice paint"));
            output.textures_delta.clear();
            (rect, shape)
        };
        let (rect, normal) = frame(vec![], false, false);
        assert_eq!(normal.fill, tokens.raised);
        assert_eq!(normal.corner_radius, egui::CornerRadius::same(3));
        assert_eq!(normal.stroke, egui::Stroke::new(1., tokens.border));
        let (_, hover) = frame(vec![Event::PointerMoved(rect.center())], false, false);
        assert_eq!(hover.fill, tokens.hover);
        let (_, pressed) = frame(vec![pointer(rect.center(), true)], false, false);
        assert_eq!(pressed.fill, tokens.pressed);
        let _ = frame(vec![pointer(rect.center(), false), Event::PointerGone], true, false);
        ctx.memory_mut(|m| m.surrender_focus(m.focused().unwrap_or(egui::Id::NULL)));
        let (_, selected) = frame(vec![], true, false);
        assert_eq!(selected.fill, tokens.selected);
        assert_eq!(selected.stroke, egui::Stroke::new(1., tokens.accent));
        let _ = frame(vec![], true, true);
        let (_, focused) = frame(vec![], true, false);
        assert_eq!(focused.stroke, egui::Stroke::new(2., tokens.focus_ring));
    }

    fn commands(output: &egui::FullOutput) -> Vec<ViewportCommand> {
        output.viewport_output.get(&ViewportId::ROOT).map(|viewport| viewport.commands.clone()).unwrap_or_default()
    }

    #[test]
    fn dux1c_search_parent_and_named_leaf_have_actual_slot_geometry() {
        let ctx = egui::Context::default();
        crate::install_runtime(&ctx, crate::decide_frame(), "en");
        crate::icons::install();
        crate::theme::install(&ctx);
        ctx.enable_accesskit();
        let rect = Rect::from_min_max(egui::pos2(784.0, 8.0), egui::pos2(1152.0, 39.0));
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0, 640.0))), ..Default::default() };
        let mut ids = None;
        let mut output = ctx.run_ui(input, |ui| {
            let mut field = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
            field.set_clip_rect(rect.intersect(ui.clip_rect()));
            let parent = field.unique_id();
            let response = search_box(&mut field, theme::Tokens::from_theme(theme::ThemeChoice::White, true, false), "Search", "Search", true);
            assert_eq!(response.rect, rect);
            ids = Some((parent, response.id));
        });
        let (parent, leaf) = ids.unwrap_or_else(|| panic!("actual field"));
        let hit = ctx.widget_rect_last_pass(leaf).unwrap_or_else(|| panic!("actual leaf"));
        assert_eq!(hit.parent_id, parent);
        assert_eq!(hit.rect, rect);
        assert_eq!(hit.interact_rect, rect);
        let tree = output.platform_output.accesskit_update.take().unwrap_or_else(|| panic!("accessibility tree"));
        let node = tree.nodes.iter().find(|(id, _)| *id == leaf.accesskit_id()).unwrap_or_else(|| panic!("named leaf"));
        assert_eq!(node.1.role(), egui::accesskit::Role::Button);
        assert_eq!(node.1.label(), Some("Search"));
        let bounds = node.1.bounds().unwrap_or_else(|| panic!("leaf bounds"));
        assert_eq!([bounds.x0, bounds.y0, bounds.x1, bounds.y1], [784.0, 8.0, 1152.0, 39.0]);
        let generic = tree.nodes.iter().find(|(id, _)| *id == parent.accesskit_id()).unwrap_or_else(|| panic!("actual container"));
        assert!(generic.1.children().contains(&leaf.accesskit_id()));
        assert_eq!(
            ctx.widget_rect_last_pass(parent).unwrap_or_else(|| panic!("actual parent widget")).rect,
            rect,
            "field must retain its parent geometry"
        );
        output.textures_delta.clear();
    }

    #[test]
    fn dux1c_ribbon_card_keeps_band_and_semantic_edge_at_both_scales() {
        for (choice, dark, gutter, fill, edge) in [
            (theme::ThemeChoice::White, false, 0xF0, 0xFF, 0xD2),
            (theme::ThemeChoice::Black, true, 0x0A, 0x29, 0x36),
            (theme::ThemeChoice::System, false, 0xF0, 0xFF, 0xD2),
            (theme::ThemeChoice::System, true, 0x0A, 0x29, 0x36),
            (theme::ThemeChoice::DarkGray, true, 0x33, 0x34, 0x4C),
            (theme::ThemeChoice::Colorful, false, 0xF0, 0xF2, 0xD2),
        ] {
            let tokens = theme::Tokens::from_theme(choice, true, dark);
            assert_eq!(tokens.chrome.to_array(), [gutter, gutter, gutter, 0xFF]);
            assert_eq!(tokens.ribbon.r(), fill);
            assert_eq!(tokens.ribbon_card_border.to_array(), [edge, edge, edge, 0xFF]);
            for width in [640.0, 1920.0] {
                for scale in [1.0, 1.25] {
                    let ctx = egui::Context::default();
                    ctx.set_pixels_per_point(scale);
                    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 480.0))), ..Default::default() };
                    let mut band = Rect::NOTHING;
                    let mut output = ctx.run_ui(input, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        band = Rect::from_min_size(ui.next_widget_position(), egui::vec2(ui.available_width(), 98.0));
                        ribbon_surface(ui, tokens, |ui| {
                            assert_eq!(ui.max_rect(), band.shrink2(egui::vec2(12.0, 4.0)));
                        });
                        assert_eq!(ui.next_widget_position().y, band.bottom(), "card must not grow the ribbon band");
                    });
                    let card = band.shrink2(egui::vec2(8.0, 0.0));
                    let rects = output
                        .shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::Rect(rect) => Some(rect),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    assert!(rects.iter().any(|r| r.rect == band && r.fill == tokens.chrome && r.stroke.is_empty()));
                    assert_eq!(
                        rects
                            .iter()
                            .filter(|r| {
                                r.rect == card
                                    && r.fill == tokens.ribbon
                                    && r.corner_radius == egui::CornerRadius::same(6)
                                    && r.stroke == egui::Stroke::new(1.0, tokens.ribbon_card_border)
                                    && r.stroke_kind == egui::StrokeKind::Inside
                            })
                            .count(),
                        1,
                        "one rounded painted card"
                    );
                    if tokens.ribbon_accent.a() > 0 {
                        let accent = rects.iter().find(|r| r.fill == tokens.ribbon_accent).unwrap_or_else(|| panic!("missing Colorful accent"));
                        assert!(card.shrink(1.0).contains_rect(accent.rect));
                        assert!(accent.rect.left() >= card.left() + 6.0 && accent.rect.right() <= card.right() - 6.0);
                        assert_eq!(accent.rect.height(), 3.0);
                    }
                    output.textures_delta.clear();
                }
            }
        }
    }

    #[test]
    fn resize_direction_at_maps_edges_corners_and_centre() {
        let rect = Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(300.0, 200.0));
        assert_eq!(resize_direction_at(egui::pos2(10.0, 120.0), rect, 5.0), Some(egui::ResizeDirection::West));
        assert_eq!(resize_direction_at(egui::pos2(310.0, 120.0), rect, 5.0), Some(egui::ResizeDirection::East));
        assert_eq!(resize_direction_at(egui::pos2(160.0, 20.0), rect, 5.0), Some(egui::ResizeDirection::North));
        assert_eq!(resize_direction_at(egui::pos2(160.0, 220.0), rect, 5.0), Some(egui::ResizeDirection::South));
        assert_eq!(resize_direction_at(egui::pos2(10.0, 20.0), rect, 5.0), Some(egui::ResizeDirection::NorthWest));
        assert_eq!(resize_direction_at(egui::pos2(310.0, 20.0), rect, 5.0), Some(egui::ResizeDirection::NorthEast));
        assert_eq!(resize_direction_at(egui::pos2(10.0, 220.0), rect, 5.0), Some(egui::ResizeDirection::SouthWest));
        assert_eq!(resize_direction_at(egui::pos2(310.0, 220.0), rect, 5.0), Some(egui::ResizeDirection::SouthEast));
        assert_eq!(resize_direction_at(egui::pos2(160.0, 120.0), rect, 5.0), None);
        assert_eq!(resize_direction_at(egui::pos2(0.0, 0.0), rect, 5.0), None);
    }

    #[test]
    fn integrated_titlebar_drags_and_maximizes_but_controls_do_not_drag() {
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let title = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 40.0));
        let control = Rect::from_min_max(egui::pos2(720.0, 8.0), egui::pos2(790.0, 32.0));
        let mut control_clicks = 0;
        let body = |ctx: &egui::Context, events: Vec<Event>, time: f64, control_clicks: &mut i32| {
            let mut output = run(ctx, events, time, |ui| {
                let action = titlebar_action(ui, title, "test");
                apply_titlebar_action(ui.ctx(), None, action, false);
                let response = ui.interact(control, ui.make_persistent_id("titlebar-control"), egui::Sense::click());
                if response.clicked() {
                    *control_clicks += 1;
                }
            });
            output.textures_delta.clear();
            output
        };
        let empty = egui::pos2(300.0, 20.0);
        let _ = body(&ctx, vec![Event::PointerMoved(empty)], 0.10, &mut control_clicks);
        let _ = body(&ctx, vec![pointer(empty, true)], 0.20, &mut control_clicks);
        let dragged = body(&ctx, vec![Event::PointerMoved(egui::pos2(340.0, 20.0))], 0.30, &mut control_clicks);
        assert!(commands(&dragged).contains(&ViewportCommand::StartDrag), "titlebar drag hands move to the OS: {:?}", commands(&dragged));
        let _ = body(&ctx, vec![pointer(egui::pos2(340.0, 20.0), false)], 0.40, &mut control_clicks);

        let mut maximized = false;
        for (index, time) in [(0, 0.60), (1, 0.66), (2, 0.70), (3, 0.76)] {
            let pressed = index % 2 == 0;
            let output = body(&ctx, vec![pointer(empty, pressed)], time, &mut control_clicks);
            maximized |= commands(&output).contains(&ViewportCommand::Maximized(true));
        }
        assert!(maximized, "double-clicking the titlebar toggles maximize");

        let output = body(&ctx, vec![pointer(control.center(), false)], 0.90, &mut control_clicks);
        assert!(!commands(&output).contains(&ViewportCommand::StartDrag));
        let _ = body(&ctx, vec![Event::PointerMoved(control.center())], 1.0, &mut control_clicks);
        let _ = body(&ctx, vec![pointer(control.center(), true)], 1.1, &mut control_clicks);
        let _ = body(&ctx, vec![pointer(control.center(), false)], 1.2, &mut control_clicks);
        assert_eq!(control_clicks, 1, "caption control receives its click");
        let _ = body(&ctx, vec![Event::PointerMoved(control.center()), pointer(control.center(), true)], 1.3, &mut control_clicks);
        let output = body(&ctx, vec![Event::PointerMoved(egui::pos2(700.0, 20.0))], 1.4, &mut control_clicks);
        assert!(!commands(&output).contains(&ViewportCommand::StartDrag), "dragging from a caption control never moves the window");
    }

    #[test]
    fn integrated_resize_edge_requests_begin_resize() {
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let body = |events: Vec<Event>, time: f64| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0))),
                events,
                time: Some(time),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let _ = ui;
                resize_zones(ui.ctx(), None, "edge-test", true);
            });
            output.textures_delta.clear();
            output
        };
        let edge = egui::pos2(2.0, 250.0);
        let _ = body(vec![], 0.05);
        let _ = body(vec![Event::PointerMoved(edge)], 0.1);
        let press = body(vec![pointer(edge, true)], 0.2);
        let moved = body(vec![Event::PointerMoved(egui::pos2(10.0, 250.0))], 0.3);
        let found = commands(&press)
            .iter()
            .chain(commands(&moved).iter())
            .any(|command| matches!(command, ViewportCommand::BeginResize(egui::ResizeDirection::West)));
        assert!(found, "left edge press/drag requests west resize: {:?} {:?}", commands(&press), commands(&moved));
        let _ = body(vec![pointer(egui::pos2(10.0, 250.0), false)], 0.4);
    }

    #[test]
    fn resize_zones_leave_scrollbar_and_status_controls_clickable() {
        let scrollbar = Rect::from_min_max(egui::pos2(792.0, 80.0), egui::pos2(800.0, 420.0));
        let slider = Rect::from_min_max(egui::pos2(520.0, 486.0), egui::pos2(680.0, 500.0));
        let resized = |start: Pos2, end: Pos2, direction: egui::ResizeDirection| {
            let ctx = egui::Context::default();
            ctx.set_fonts(egui::FontDefinitions::empty());
            let body = |events: Vec<Event>, time: f64| {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0))),
                    events,
                    time: Some(time),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    let _ = ui.interact(scrollbar, ui.make_persistent_id("test-scrollbar"), egui::Sense::click_and_drag());
                    let _ = ui.interact(slider, ui.make_persistent_id("test-status-slider"), egui::Sense::click_and_drag());
                    resize_zones(ui.ctx(), None, "blocker-test", true);
                });
                output.textures_delta.clear();
                output
            };
            let _ = body(vec![], 0.05);
            let _ = body(vec![Event::PointerMoved(start)], 0.1);
            let press = body(vec![pointer(start, true)], 0.2);
            let moved = body(vec![Event::PointerMoved(end)], 0.3);
            let _ = body(vec![pointer(end, false)], 0.4);
            commands(&press)
                .iter()
                .chain(commands(&moved).iter())
                .any(|command| matches!(command, ViewportCommand::BeginResize(actual) if *actual == direction))
        };
        assert!(!resized(egui::pos2(797.0, 250.0), egui::pos2(780.0, 250.0), egui::ResizeDirection::East));
        assert!(resized(egui::pos2(797.0, 40.0), egui::pos2(780.0, 40.0), egui::ResizeDirection::East));
        assert!(!resized(egui::pos2(600.0, 498.0), egui::pos2(600.0, 480.0), egui::ResizeDirection::South));
        assert!(resized(egui::pos2(200.0, 498.0), egui::pos2(200.0, 480.0), egui::ResizeDirection::South));
    }

    #[test]
    fn modal_titlebar_overlay_stays_above_foreground_dialog() {
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let mut modal_clicks = 0;
        let body = |events: Vec<Event>, time: f64, modal_clicks: &mut i32| {
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0));
            let mut output = run(&ctx, events, time, |ui| {
                egui::Area::new(egui::Id::unique("test-foreground-modal")).order(egui::Order::Foreground).fixed_pos(Pos2::ZERO).show(
                    ui.ctx(),
                    |ui| {
                        let response = ui.interact(rect, ui.make_persistent_id("modal-blocker"), egui::Sense::click());
                        if response.clicked() {
                            *modal_clicks += 1;
                        }
                    },
                );
                modal_titlebar_overlay(ui.ctx(), None, "test-modal");
            });
            output.textures_delta.clear();
            output
        };
        let bar_point = egui::pos2(300.0, theme::size::TOP_BAR * 0.5);
        let _ = body(vec![], 0.05, &mut modal_clicks);
        let _ = body(vec![Event::PointerMoved(bar_point)], 0.10, &mut modal_clicks);
        let press = body(vec![pointer(bar_point, true)], 0.20, &mut modal_clicks);
        let moved = body(vec![Event::PointerMoved(egui::pos2(340.0, bar_point.y))], 0.30, &mut modal_clicks);
        let dragged = commands(&press).iter().chain(commands(&moved).iter()).any(|command| matches!(command, ViewportCommand::StartDrag));
        let _ = body(vec![pointer(egui::pos2(340.0, bar_point.y), false)], 0.40, &mut modal_clicks);
        assert!(dragged, "modal titlebar strip still starts a window drag above the modal layer");
        let below = egui::pos2(300.0, 300.0);
        let _ = body(vec![Event::PointerMoved(below)], 0.50, &mut modal_clicks);
        let _ = body(vec![pointer(below, true)], 0.60, &mut modal_clicks);
        let _ = body(vec![pointer(below, false)], 0.70, &mut modal_clicks);
        assert_eq!(modal_clicks, 1, "the modal still receives clicks below the titlebar strip");
    }

    #[test]
    fn modal_titlebar_overlay_close_button_works_above_dialog() {
        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        crate::install_ui_fonts(&ctx, "en");
        let decision = pho_window::policy::Decision {
            frame: Frame::Integrated(Captions {
                family: pho_ui::shell::CaptionFamily::Windows,
                layout: pho_window::Layout {
                    left: Vec::new(),
                    right: vec![pho_window::Button::Minimize, pho_window::Button::Maximize, pho_window::Button::Close],
                },
            }),
            overridden: None,
            desktop: pho_window::desktop::Desktop { kind: pho_window::desktop::DesktopKind::Other, ssd: None, gtk_theme: None, icon_theme: None },
        };
        crate::install_runtime(&ctx, decision, "en");
        let captions = Captions {
            family: pho_ui::shell::CaptionFamily::Windows,
            layout: pho_window::Layout {
                left: Vec::new(),
                right: vec![pho_window::Button::Minimize, pho_window::Button::Maximize, pho_window::Button::Close],
            },
        };
        let plan = CaptionPlan::new(&captions, false);
        let mut modal_clicks = 0;
        let body = |events: Vec<Event>, time: f64, modal_clicks: &mut i32| {
            let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 500.0));
            let mut output = run(&ctx, events, time, |ui| {
                egui::Area::new(egui::Id::unique("modal-fg-caption-test")).order(egui::Order::Foreground).fixed_pos(Pos2::ZERO).show(
                    ui.ctx(),
                    |ui| {
                        let response = ui.interact(screen, ui.make_persistent_id("modal-fg-caption-block"), egui::Sense::click());
                        if response.clicked() {
                            *modal_clicks += 1;
                        }
                    },
                );
                modal_titlebar_overlay_with(ui.ctx(), None, "caption-test", Some((captions.clone(), plan.clone())));
            });
            output.textures_delta.clear();
            output
        };
        let close = egui::pos2(777.0, theme::size::TOP_BAR * 0.5);
        let _ = body(vec![], 0.05, &mut modal_clicks);
        let _ = body(vec![Event::PointerMoved(close)], 0.10, &mut modal_clicks);
        let _ = body(vec![pointer(close, true)], 0.20, &mut modal_clicks);
        let released = body(vec![pointer(close, false)], 0.30, &mut modal_clicks);
        assert!(commands(&released).contains(&ViewportCommand::Close), "modal titlebar Close closes: {:?}", commands(&released));
        let _ = body(vec![Event::PointerMoved(egui::pos2(777.0, 20.0))], 0.40, &mut modal_clicks);
        let _ = body(vec![pointer(egui::pos2(777.0, 20.0), true)], 0.50, &mut modal_clicks);
        let moved = body(vec![Event::PointerMoved(egui::pos2(700.0, 20.0))], 0.60, &mut modal_clicks);
        assert!(!commands(&moved).contains(&ViewportCommand::StartDrag), "dragging from caption button above modal does not move window");
        let _ = body(vec![pointer(egui::pos2(700.0, 20.0), false)], 0.70, &mut modal_clicks);
        assert_eq!(modal_clicks, 0);
        let below = egui::pos2(300.0, 300.0);
        let _ = body(vec![Event::PointerMoved(below)], 0.80, &mut modal_clicks);
        let _ = body(vec![pointer(below, true)], 0.90, &mut modal_clicks);
        let _ = body(vec![pointer(below, false)], 1.00, &mut modal_clicks);
        assert_eq!(modal_clicks, 1);
    }
}
