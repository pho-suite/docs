//! Reusable Office-style chrome components shared by the editor shell (and later Sheets/Presentations).
//!
//! These helpers own only layout, theme tokens and accessible labels; they take no document or
//! engine state, so another suite app can reuse the same titlebar, ribbon, Backstage, modal dialog,
//! Navigation pane and status-bar building blocks.

use egui::{Align, Layout, RichText, Ui};
use pho_theme::ControlSize;
use pho_ui::buttons::{Arrangement, Button, IconButton};
use pho_ui::contract::{Bind, Pad, Props as _, Show as _, ShowContainer as _};
use pho_ui::dialog::Dialog;
use pho_ui::display::Icon;
use pho_ui::style::Variant;

use crate::icons::UiIcon;
use crate::theme;

/// A row of right-aligned caption buttons added right-to-left (Close stays rightmost).
pub(crate) const CAPTION_BUTTON_ORDER: [(UiIcon, u8); 3] = [(UiIcon::Close, 2), (UiIcon::Maximize, 1), (UiIcon::Minimize, 0)];

pub(crate) fn caption_buttons(ui: &mut Ui, tokens: theme::Tokens) {
    for (icon, action) in CAPTION_BUTTON_ORDER {
        let label = match action {
            0 => crate::i18n::t("Minimize"),
            1 => crate::i18n::t("Maximize"),
            _ => crate::i18n::t("Close"),
        };
        let shown = IconButton::new(crate::icons::spec(icon)).label(label).size(ControlSize::Sm).show(ui);
        let clicked = shown.clicked();
        shown.response.on_hover_text(label);
        if clicked {
            match action {
                0 => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                1 => {
                    let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
                _ => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }
    }
    let _ = tokens;
}

/// Word-style AutoSave toggle pill (local recovery-draft autosave; no cloud claim).
pub(crate) fn auto_save_pill(ui: &mut Ui, tokens: theme::Tokens, enabled: bool) -> bool {
    let label = if enabled { crate::i18n::t("AutoSave On") } else { crate::i18n::t("AutoSave Off") };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(118.0, 24.0), egui::Sense::click());
    let fill = tokens.raised;
    let stroke = tokens.border;
    ui.painter().rect_filled(rect, 12.0, fill);
    ui.painter().rect_stroke(rect, 12.0, egui::Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
    let track = egui::Rect::from_min_size(egui::pos2(rect.left() + 8.0, rect.center().y - 6.0), egui::vec2(26.0, 12.0));
    ui.painter().rect_filled(track, 6.0, if enabled { tokens.success } else { tokens.divider });
    let knob_x = if enabled { track.right() - 6.0 } else { track.left() + 6.0 };
    ui.painter().circle_filled(egui::pos2(knob_x, track.center().y), 4.5, if enabled { tokens.on_success } else { tokens.raised });
    ui.painter().text(
        egui::pos2(rect.left() + 40.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(theme::font::CAPTION),
        tokens.text_primary,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned()));
    let clicked = response.clicked();
    response.on_hover_text(format!("{} — {}", label, crate::i18n::t("Local recovery-draft autosave (no cloud AutoSave)")));
    clicked
}

/// Centered rounded command-search box in the title row.
pub(crate) fn search_box(ui: &mut Ui, tokens: theme::Tokens, width: f32, label: &str, tooltip: &str, enabled: bool) -> bool {
    let width = width.clamp(150.0, 360.0);
    let frame = egui::Frame::new()
        .fill(tokens.sunken)
        .stroke(egui::Stroke::new(1.0, tokens.border))
        .corner_radius(theme::radius::LG + 6.0)
        .inner_margin(egui::Margin::symmetric(theme::spacing::MD as i8, theme::spacing::XS as i8));
    let shown = frame.show(ui, |ui| {
        ui.set_width(width - 2.0 * theme::spacing::MD);
        ui.horizontal_centered(|ui| {
            let _ = Icon::new(crate::icons::spec(UiIcon::Search)).show(ui);
            ui.label(RichText::new(label).size(theme::font::LABEL).color(tokens.text_secondary));
        });
    });
    let rect = shown.response.rect;
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let response = ui.interact(rect, ui.make_persistent_id("pho-docs-top-search"), sense);
    let clicked = enabled && response.clicked();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label.to_owned()));
    response.on_hover_text(tooltip);
    clicked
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

/// A Word-style ribbon surface: full-width strip with group content and a bottom divider.
pub(crate) fn ribbon_surface(ui: &mut Ui, tokens: theme::Tokens, add: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, theme::size::RIBBON), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, tokens.ribbon);
    if tokens.ribbon_accent.a() > 0 {
        ui.painter().rect_filled(egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.right(), rect.top() + 3.0)), 0.0, tokens.ribbon_accent);
    }
    let inner = rect.shrink2(egui::vec2(theme::spacing::SM, theme::spacing::XS));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    add(&mut child);
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], egui::Stroke::new(1.0, tokens.divider));
}

/// A ribbon group: content with the group caption pinned to the bottom and an optional launcher.
pub(crate) fn ribbon_group(ui: &mut Ui, tokens: theme::Tokens, label: &str, add: impl FnOnce(&mut Ui)) {
    let _ = ribbon_group_with_launcher(ui, tokens, label, add, None);
}

/// Ribbon group with an optional bottom-right dialog launcher; returns true when the launcher is clicked.
pub(crate) fn ribbon_group_with_launcher(
    ui: &mut Ui,
    tokens: theme::Tokens,
    label: &str,
    add: impl FnOnce(&mut Ui),
    launcher: Option<(&'static str, &'static str)>,
) -> bool {
    let mut clicked = false;
    ui.vertical(|ui| {
        ui.set_min_height((theme::size::RIBBON - 8.0).max(24.0));
        add(ui);
        let group_width = ui.min_rect().width().max(40.0);
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.allocate_ui_with_layout(egui::vec2(group_width, 16.0), Layout::left_to_right(Align::Center), |ui| {
                ui.label(RichText::new(label).size(theme::font::CAPTION).color(tokens.text_secondary));
                if let Some((symbol, tooltip)) = launcher {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        clicked = group_launcher(ui, tokens, symbol, tooltip, true);
                    });
                }
            });
        });
    });
    clicked
}

/// Group launcher arrow (the small dialog launcher in the bottom-right of a ribbon group).
pub(crate) fn group_launcher(ui: &mut Ui, tokens: theme::Tokens, _label: &str, tooltip: &str, enabled: bool) -> bool {
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tooltip.to_owned()));
    let color = if enabled { tokens.text_secondary } else { tokens.divider };
    let stroke = egui::Stroke::new(1.0, color);
    let start = egui::pos2(rect.left() + 4.0, rect.bottom() - 4.0);
    let end = egui::pos2(rect.right() - 4.0, rect.top() + 4.0);
    ui.painter().line_segment([start, end], stroke);
    ui.painter().line_segment([end, egui::pos2(end.x - 4.0, end.y)], stroke);
    ui.painter().line_segment([end, egui::pos2(end.x, end.y + 4.0)], stroke);
    let clicked = response.clicked();
    response.on_hover_text(tooltip);
    clicked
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

/// A Backstage/Start left-rail item (icon + label, selected accent strip).
pub(crate) fn rail_item(ui: &mut Ui, tokens: theme::Tokens, label: &'static str, icon: UiIcon, selected: bool, enabled: bool, tooltip: &str) -> bool {
    let variant = if selected { Variant::PRIMARY } else { Variant::GHOST };
    let shown = ui.add_enabled_ui(enabled, |ui| Button::new(label).icon(crate::icons::spec(icon)).variant(variant).size(ControlSize::Sm).show(ui));
    let clicked = shown.inner.clicked();
    shown.response.on_hover_text(tooltip);
    let _ = tokens;
    clicked
}

/// Modal Office dialog frame (craft-ui focus trap + Escape/close handling), with a body width.
pub(crate) fn dialog_shell<R>(ui: &mut Ui, title: &'static str, open: &mut bool, width: f32, mut body: impl FnMut(&mut Ui) -> R) -> Option<R> {
    let mut result = None;
    Dialog::new(title).pad(Pad::Control).opened(Bind::bound(open)).show(ui, |ui, _cx| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        result = Some(body(ui));
        let _ = ui.allocate_space(egui::vec2(1.0, theme::spacing::SM));
    });
    result
}

/// Reusable Options dialog: left category rail, right scrollable content and OK/Cancel footer.
/// Returns true when the dialog was closed (OK, Cancel, close action or Escape).
pub(crate) fn options_dialog(
    ui: &mut Ui,
    title: &'static str,
    open: &mut bool,
    nav: &[(&'static str, bool, &'static str)],
    mut selected: usize,
    on_nav: &mut dyn FnMut(usize) -> usize,
    mut body: impl FnMut(&mut Ui),
) -> bool {
    let tokens = theme::tokens(ui);
    let mut closed = false;
    let mut chosen_nav: Option<usize> = None;
    let mut cancel_pressed = false;
    let body_height = (ui.ctx().input(|input| input.viewport_rect().height()) - 230.0).clamp(380.0, 640.0);
    let shown = dialog_shell(ui, title, open, 820.0, |ui| {
        ui.horizontal(|ui| {
            ui.set_min_height(body_height);
            ui.vertical(|ui| {
                ui.set_width(160.0);
                for (index, (label, enabled, tooltip)) in nav.iter().enumerate() {
                    let active = index == selected;
                    let text = if !*enabled {
                        tokens.text_secondary
                    } else if active {
                        tokens.accent_text
                    } else {
                        tokens.text_primary
                    };
                    let fill = if !*enabled || !active { tokens.frame } else { tokens.selected };
                    let response = ui.add_enabled(
                        *enabled,
                        egui::Button::new(RichText::new(*label).size(theme::font::LABEL).color(text))
                            .fill(fill)
                            .stroke(egui::Stroke::new(1.0, if active && *enabled { tokens.accent } else { tokens.frame }))
                            .corner_radius(theme::radius::SM)
                            .min_size(egui::vec2(148.0, 28.0)),
                    );
                    if *enabled && response.clicked() {
                        chosen_nav = Some(index);
                    }
                    response.on_hover_text(*tooltip);
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_min_width(620.0);
                egui::ScrollArea::vertical().id_salt("pho-docs-office-options-scroll").max_height(body_height).auto_shrink([false, false]).show(
                    ui,
                    |ui| {
                        body(ui);
                        ui.add_space(theme::spacing::SM);
                    },
                );
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let cancel = Button::new(crate::i18n::t("Cancel")).variant(Variant::GHOST).size(ControlSize::Sm).show(ui);
                if cancel.clicked() {
                    cancel_pressed = true;
                    closed = true;
                }
                let ok = Button::new(crate::i18n::t("OK")).variant(Variant::PRIMARY).size(ControlSize::Sm).show(ui);
                if ok.clicked() {
                    closed = true;
                }
            });
        });
    });
    if let Some(index) = chosen_nav {
        selected = on_nav(index);
    }
    let _ = shown;
    if closed || !*open || cancel_pressed {
        return true;
    }
    let _ = selected;
    false
}

/// A compact label + optional icon used by status bars and inline metadata.
pub(crate) fn status_label(ui: &mut Ui, tokens: theme::Tokens, label: &str, tooltip: Option<&str>) -> egui::Response {
    let response = ui.label(RichText::new(label).size(theme::font::CAPTION).color(tokens.text_secondary));
    if let Some(tooltip) = tooltip { response.on_hover_text(tooltip) } else { response }
}

/// Flat table header/row helper for Backstage recent lists (no external data source).
/// Returns `(primary_clicked, secondary_clicked)`; the optional secondary action sits left of the primary.
pub(crate) fn table_row(
    ui: &mut Ui,
    tokens: theme::Tokens,
    name: &str,
    detail: &str,
    action_label: &str,
    enabled: bool,
    secondary_label: Option<&str>,
) -> (bool, bool) {
    let mut clicked = false;
    let mut secondary_clicked = false;
    ui.horizontal(|ui| {
        let _ = Icon::new(crate::icons::spec(UiIcon::File)).show(ui);
        ui.vertical(|ui| {
            ui.label(RichText::new(name).size(theme::font::LABEL).color(tokens.text_primary));
            if !detail.is_empty() {
                ui.label(RichText::new(detail).size(theme::font::CAPTION).color(tokens.text_secondary));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let response = ui
                .add_enabled(enabled, egui::Button::new(RichText::new(action_label).size(theme::font::LABEL).color(tokens.accent_text)).frame(false));
            if response.clicked() {
                clicked = true;
            }
            if let Some(label) = secondary_label {
                let response =
                    ui.add_enabled(enabled, egui::Button::new(RichText::new(label).size(theme::font::LABEL).color(tokens.text_primary)).frame(false));
                if response.clicked() {
                    secondary_clicked = true;
                }
            }
        });
    });
    (clicked, secondary_clicked)
}
/// A selectable list/dialog option row (used by Font/Paragraph dialogs and similar Office pickers).
pub(crate) fn choice_button(ui: &mut Ui, tokens: theme::Tokens, label: &str, selected: bool, enabled: bool, width: f32) -> bool {
    let text_color = if !enabled {
        tokens.text_secondary
    } else if selected {
        tokens.accent_text
    } else {
        tokens.text_primary
    };
    let fill = if !enabled {
        tokens.frame
    } else if selected {
        tokens.selected
    } else {
        tokens.raised
    };
    let stroke = if selected { tokens.accent } else { tokens.border };
    let response = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).size(theme::font::LABEL).color(text_color))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, stroke))
            .corner_radius(theme::radius::SM)
            .min_size(egui::vec2(width, 22.0)),
    );
    let clicked = response.clicked();
    response.on_hover_text(label);
    clicked
}

/// A Start/Backstage template card with a paper thumbnail, title and optional subtitle.
pub(crate) fn template_card(ui: &mut Ui, tokens: theme::Tokens, title: &str, subtitle: &str, width: f32, height: f32, enabled: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, title.to_owned()));
    let clicked = enabled && response.clicked();
    let hovered = enabled && response.hovered();
    response.on_hover_text(if subtitle.is_empty() { title.to_owned() } else { format!("{title} — {subtitle}") });
    let thumb = egui::Rect::from_min_size(rect.min, egui::vec2(width, (height - 30.0).max(32.0)));
    ui.painter().rect_filled(thumb, 0.0, tokens.page);
    ui.painter().rect_stroke(thumb, 0.0, egui::Stroke::new(1.0, tokens.border), egui::StrokeKind::Inside);
    if !subtitle.is_empty() {
        let ink = if tokens.page_recolor { tokens.accent_text } else { tokens.accent };
        ui.painter().text(thumb.center(), egui::Align2::CENTER_CENTER, subtitle, egui::FontId::proportional(theme::font::CAPTION), ink);
    }
    if hovered {
        ui.painter().rect_stroke(thumb, 0.0, egui::Stroke::new(2.0, tokens.accent), egui::StrokeKind::Inside);
    }
    ui.painter().text(
        egui::pos2(rect.center().x, rect.bottom() - 12.0),
        egui::Align2::CENTER_CENTER,
        title,
        egui::FontId::proportional(theme::font::CAPTION),
        if enabled { tokens.text_primary } else { tokens.text_secondary },
    );
    clicked
}

/// A pill chip used for Backstage Recent/Favorites/Shared filters.
pub(crate) fn chip(ui: &mut Ui, tokens: theme::Tokens, label: &str, active: bool, enabled: bool, tooltip: &str) -> bool {
    let color = if !enabled {
        tokens.text_secondary
    } else if active {
        tokens.on_accent
    } else {
        tokens.text_primary
    };
    let fill = if active { tokens.accent } else { tokens.raised };
    let stroke = if active { tokens.accent } else { tokens.border };
    let response = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).size(theme::font::LABEL).color(color))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, stroke))
            .corner_radius(14.0)
            .min_size(egui::vec2(64.0, 26.0)),
    );
    let clicked = response.clicked();
    response.on_hover_text(tooltip);
    clicked
}

/// A rounded Backstage/toolbar search field with a leading search icon; returns the text response.
pub(crate) fn search_field(ui: &mut Ui, tokens: theme::Tokens, query: &mut String, hint: &str, width: f32) -> egui::Response {
    let frame = egui::Frame::new()
        .fill(tokens.raised)
        .stroke(egui::Stroke::new(1.0, tokens.border))
        .corner_radius(theme::radius::SM)
        .inner_margin(egui::Margin::symmetric(theme::spacing::SM as i8, theme::spacing::XS as i8));
    let mut response: Option<egui::Response> = None;
    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            let _ = Icon::new(crate::icons::spec(UiIcon::Search)).show(ui);
            response =
                Some(ui.add(egui::TextEdit::singleline(query).frame(egui::Frame::NONE).desired_width((width - 30.0).max(60.0)).hint_text(hint)));
        });
    });
    response.unwrap_or_else(|| ui.interact(egui::Rect::NOTHING, ui.make_persistent_id("pho-docs-search-field"), egui::Sense::hover()))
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
    let variant = if selected { Variant::PRIMARY } else { Variant::GHOST };
    let shown = ui.add_enabled_ui(enabled, |ui| {
        Button::new(label).icon(crate::icons::spec(icon)).variant(variant).size(ControlSize::Sm).arrangement(Arrangement::Stacked).show(ui)
    });
    let clicked = shown.inner.clicked();
    shown.response.on_hover_text(tooltip);
    let _ = tokens;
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
    shown.response.on_hover_text(reason);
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

/// Invisible 5 px edge/corner hit zones for an integrated (decoration-less) viewport.
pub(crate) fn resize_zones(ctx: &egui::Context, viewport: Option<egui::ViewportId>, name: &'static str, integrated: bool) {
    if !integrated {
        return;
    }
    egui::Area::new(egui::Id::unique(("pho-docs-resize-area", name))).order(egui::Order::Foreground).fixed_pos(egui::Pos2::ZERO).show(ctx, |ui| {
        let rect = ctx.input(|input| input.viewport_rect());
        let grip = 5.0;
        let strips = [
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
        ];
        for (index, (strip, direction, cursor)) in strips.into_iter().enumerate() {
            if strip.width() <= 0.0 || strip.height() <= 0.0 {
                continue;
            }
            let response = ui.interact(strip, ui.make_persistent_id(("pho-docs-resize", name, index)), egui::Sense::click_and_drag());
            if response.hovered() {
                let _ = ui.input(|input| input.pointer.hover_pos()).and_then(|pos| resize_direction_at(pos, rect, grip));
                ctx.set_cursor_icon(cursor);
            }
            if response.drag_started_by(egui::PointerButton::Primary) {
                let command = egui::ViewportCommand::BeginResize(direction);
                match viewport {
                    Some(viewport) => ctx.send_viewport_cmd_to(viewport, command),
                    None => ctx.send_viewport_cmd(command),
                }
            }
        }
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

    fn commands(output: &egui::FullOutput) -> Vec<ViewportCommand> {
        output.viewport_output.get(&ViewportId::ROOT).map(|viewport| viewport.commands.clone()).unwrap_or_default()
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
}
