//! Per-document window state: engine session, tile grid, input/commands and notices.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use egui::{Color32, ColorImage, TextureHandle, TextureId, TextureOptions};
use pho_docs_engine::{BridgeReply, Command, CommandResult, EngineConfig, EngineError, Overwrite, Session, TileData};
use pho_docs_protocol::{
    BridgeEvent, BridgeRequest, BridgeResponse, ExtTextInputKind, KeyEventKind, MAX_EXT_TEXT_BYTES, MAX_SELECTION_BYTES, MouseEventKind,
    PageGeometry, PageRect,
};

use crate::commands::SelectionContext;
use crate::i18n;
use crate::state::{OptionsPage, UiPreferences};

/// LibreOffice tile coordinates use 15 twips per 96-dpi pixel.
pub(crate) const TWIPS_PER_PIXEL: i64 = 15;
/// Largest tile requested from the bridge (the protocol also caps each tile at 1024x1024).
const TILE_PIXELS: u32 = 1024;
/// Bound the number of tiles painted per document in this prototype slice.
const MAX_TILES: usize = 12;
/// Debounce for recovery-draft autosave after an edit.
pub(crate) const AUTOSAVE_DELAY: Duration = Duration::from_secs(3);
/// Cap for plain-text clipboard paste accepted by the UI (bridge chunks are smaller).
pub(crate) const MAX_CLIPBOARD_TEXT_BYTES: usize = 1024 * 1024;

/// A tile as RGBA pixels plus its document pixel origin, with lazily-created egui texture.
pub(crate) struct RenderedTile {
    pub(crate) x_px: u32,
    pub(crate) y_px: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<u8>,
    texture: Option<(TextureHandle, Option<Color32>)>,
}

fn recolor_page_bytes(pixels: &[u8], page: Color32) -> Vec<u8> {
    let mut out = Vec::with_capacity(pixels.len());
    let map = |value: u8, surface: u8| -> u8 {
        let v = u16::from(value);
        let s = u16::from(surface);
        (s + ((255 - v) * (255 - s) + 127) / 255) as u8
    };
    for pixel in pixels.as_chunks::<4>().0 {
        out.push(map(pixel[0], page.r()));
        out.push(map(pixel[1], page.g()));
        out.push(map(pixel[2], page.b()));
        out.push(pixel[3]);
    }
    out
}

impl RenderedTile {
    #[cfg(test)]
    pub(crate) fn cached_texture_id(&self) -> Option<TextureId> {
        self.texture.as_ref().map(|(texture, _)| texture.id())
    }

    #[cfg(test)]
    pub(crate) fn clear_cached_texture(&mut self) {
        self.texture = None;
    }

    /// Uploads/refreshes the tile texture and returns its egui id. `page_color` applies the
    /// Office dark/black page recolor transform; `None` keeps the rendered paper unchanged.
    pub(crate) fn texture_id(&mut self, ctx: &egui::Context, name: String, page_color: Option<Color32>) -> TextureId {
        let reuse = self.texture.as_ref().is_some_and(|(_, mode)| *mode == page_color);
        if !reuse {
            let data = match page_color {
                Some(page) => recolor_page_bytes(&self.pixels, page),
                None => self.pixels.clone(),
            };
            let image = ColorImage::from_rgba_unmultiplied([self.width as usize, self.height as usize], &data);
            self.texture = Some((ctx.load_texture(name, image, TextureOptions::LINEAR), page_color));
        }
        self.texture.as_ref().map_or(TextureId::Managed(0), |(texture, _)| texture.id())
    }
}

/// Paragraph alignment tracked for Home ribbon toggles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Alignment {
    Left,
    Center,
    Right,
    Justify,
}

impl Alignment {
    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::Left => ".uno:LeftPara",
            Self::Center => ".uno:CenterPara",
            Self::Right => ".uno:RightPara",
            Self::Justify => ".uno:JustifyPara",
        }
    }
}

/// Minimal paragraph-style gallery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParagraphStyle {
    Normal,
    Title,
    Subtitle,
    Heading1,
    Heading2,
}

impl ParagraphStyle {
    pub(crate) const ALL: [ParagraphStyle; 5] =
        [ParagraphStyle::Normal, ParagraphStyle::Title, ParagraphStyle::Subtitle, ParagraphStyle::Heading1, ParagraphStyle::Heading2];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Normal => i18n::t("Normal"),
            Self::Title => i18n::t("Title"),
            Self::Subtitle => i18n::t("Subtitle"),
            Self::Heading1 => i18n::t("Heading 1"),
            Self::Heading2 => i18n::t("Heading 2"),
        }
    }
    pub(crate) fn style_name(self) -> &'static str {
        match self {
            Self::Normal => "Standard",
            Self::Title => "Title",
            Self::Subtitle => "Subtitle",
            Self::Heading1 => "Heading 1",
            Self::Heading2 => "Heading 2",
        }
    }
    fn from_style_value(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.style_name() == value || style.label() == value)
    }
}

/// Line-spacing presets exposed in the Home ribbon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LineSpacing {
    Single,
    OneAndFifteen,
    OneAndHalf,
    Double,
}

impl LineSpacing {
    pub(crate) const ALL: [LineSpacing; 4] = [LineSpacing::Single, LineSpacing::OneAndFifteen, LineSpacing::OneAndHalf, LineSpacing::Double];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Single => i18n::t("Single"),
            Self::OneAndFifteen => i18n::t("1.15"),
            Self::OneAndHalf => i18n::t("1.5"),
            Self::Double => i18n::t("Double"),
        }
    }
    pub(crate) fn command(self) -> &'static str {
        match self {
            Self::Single => ".uno:SpacePara1",
            Self::OneAndFifteen => ".uno:SpacePara115",
            Self::OneAndHalf => ".uno:SpacePara15",
            Self::Double => ".uno:SpacePara2",
        }
    }
}

/// Page orientation exposed through Layout (real page style changes in cached LOK).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PageOrientation {
    Portrait,
    Landscape,
}

/// Paper sizes verified against LOK `PaperFormat` enum values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PageSize {
    A4,
    Letter,
    A5,
    Legal,
}

impl PageSize {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::Letter => "Letter",
            Self::A5 => "A5",
            Self::Legal => "Legal",
        }
    }
    pub(crate) fn code(self) -> u32 {
        match self {
            Self::A4 => 4,
            Self::Letter => 8,
            Self::A5 => 5,
            Self::Legal => 9,
        }
    }
}

/// Zoom presets computed against the real central canvas size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZoomPreset {
    PageWidth,
    WholePage,
}

/// Local Zoom dialog draft; no change to the actual viewport until accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ZoomDraft {
    pub(crate) percent: String,
    pub(crate) fit: Option<ZoomPreset>,
}

/// Modal insertion panels (minimal Office-style table grid/picture path prompts).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InsertPanel {
    Table { rows: String, columns: String },
    Picture { path: String },
}

/// Horizontal ruler metrics reported by LOK (only used when pageWidth > 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RulerMetrics {
    pub(crate) margin1: f32,
    pub(crate) margin2: f32,
    pub(crate) page_width: f32,
}

impl RulerMetrics {
    pub(crate) fn parse(payload: &str) -> Option<Self> {
        let margin1 = parse_json_number(payload, "margin1")?;
        let margin2 = parse_json_number(payload, "margin2")?;
        let page_width = parse_json_number(payload, "pageWidth")?;
        (page_width > 0.0 && margin1 >= 0.0 && margin2 >= 0.0).then_some(Self { margin1, margin2, page_width })
    }
}

fn parse_json_number(payload: &str, key: &str) -> Option<f32> {
    let needle = format!("\"{key}\"");
    let start = payload.find(&needle)? + needle.len();
    let rest = payload.get(start..)?;
    let colon = rest.find(':')?;
    let rest = rest.get(colon + 1..)?.trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E')).unwrap_or(rest.len());
    rest.get(..end)?.parse::<f32>().ok()
}

/// Two-way ribbon state derived from LOK state callbacks and optimistic UI updates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FontSizeState {
    /// No trustworthy size state callback has been received, or the callback was invalid.
    Unavailable,
    /// A mixed/ambiguous selection size callback.
    Mixed,
    /// LOK explicitly reported its document/default size.
    Default,
    /// Font size in points, including fractional values.
    Points(f32),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FormatState {
    pub(crate) bold: bool,
    pub(crate) italic: bool,
    pub(crate) underline: bool,
    pub(crate) strikeout: bool,
    pub(crate) subscript: bool,
    pub(crate) superscript: bool,
    pub(crate) control_codes: bool,
    pub(crate) font_name: &'static str,
    /// Actual/default/mixed font-size callback state; `Unavailable` is never displayed as Default.
    pub(crate) font_size: FontSizeState,
    pub(crate) alignment: Alignment,
    pub(crate) bullet: bool,
    pub(crate) numbering: bool,
    pub(crate) style: ParagraphStyle,
    pub(crate) line_spacing: LineSpacing,
    pub(crate) text_color: &'static str,
    pub(crate) highlight: &'static str,
}

impl Default for FormatState {
    fn default() -> Self {
        Self {
            bold: false,
            italic: false,
            underline: false,
            strikeout: false,
            subscript: false,
            superscript: false,
            control_codes: false,
            font_name: "Noto Sans",
            font_size: FontSizeState::Unavailable,
            alignment: Alignment::Left,
            bullet: false,
            numbering: false,
            style: ParagraphStyle::Normal,
            line_spacing: LineSpacing::Single,
            text_color: "Black",
            highlight: "None",
        }
    }
}

impl FormatState {
    fn parse_font_size(value: &str) -> FontSizeState {
        let value = value.trim();
        if value.is_empty() {
            return FontSizeState::Unavailable;
        }
        if value.eq_ignore_ascii_case("default") || value.eq_ignore_ascii_case("unset") {
            return FontSizeState::Default;
        }
        if value == "?" || value.eq_ignore_ascii_case("mixed") || value.eq_ignore_ascii_case("ambiguous") {
            return FontSizeState::Mixed;
        }
        let lowered = value.to_ascii_lowercase();
        let number = if lowered.ends_with("pt") { value.get(..value.len().saturating_sub(2)).unwrap_or_default().trim() } else { value };
        match number.parse::<f32>() {
            Ok(size) if size.is_finite() && size > 0.0 => FontSizeState::Points(size),
            _ => FontSizeState::Unavailable,
        }
    }

    /// Applies a `.uno:Key=value` LOK state callback payload.
    pub(crate) fn apply_state_payload<'a>(&mut self, payload: &'a str) -> Option<(&'a str, &'a str)> {
        let rest = payload.strip_prefix(".uno:")?;
        let (key, value) = rest.split_once('=')?;
        match key {
            "Bold" => self.bold = parse_true(value),
            "Italic" => self.italic = parse_true(value),
            "Underline" => self.underline = parse_true(value),
            "Strikeout" => self.strikeout = parse_true(value),
            "SubScript" => {
                self.subscript = parse_true(value);
                if self.subscript {
                    self.superscript = false;
                }
            }
            "SuperScript" => {
                self.superscript = parse_true(value);
                if self.superscript {
                    self.subscript = false;
                }
            }
            "ControlCodes" => self.control_codes = parse_true(value),
            "CharFontName" => {
                let exact = FONT_FAMILIES.iter().find(|font| **font == value);
                if let Some(font) = exact.or_else(|| FONT_FAMILIES.iter().filter(|font| value.starts_with(**font)).max_by_key(|font| font.len())) {
                    self.font_name = font;
                }
            }
            "FontHeight" | "CharHeight" => {
                // Pinned LOK state callbacks emit values such as `.uno:FontHeight=12 pt`;
                // selection/default callbacks may also report `?` or `Default`.
                self.font_size = Self::parse_font_size(value);
            }
            "FontColor" | "CharBackColor" => {
                let (selected, colors) =
                    if key == "FontColor" { (&mut self.text_color, &TEXT_COLORS[..]) } else { (&mut self.highlight, &HIGHLIGHTS[..]) };
                let color = value.parse::<i64>().ok();
                *selected = colors.iter().find(|(_, rgb)| Some(*rgb) == color).map_or("Unavailable", |(label, _)| *label);
            }
            "LeftPara" if parse_true(value) => self.alignment = Alignment::Left,
            "CenterPara" if parse_true(value) => self.alignment = Alignment::Center,
            "RightPara" if parse_true(value) => self.alignment = Alignment::Right,
            "JustifyPara" if parse_true(value) => self.alignment = Alignment::Justify,
            "SpacePara1" if parse_true(value) => self.line_spacing = LineSpacing::Single,
            "SpacePara115" if parse_true(value) => self.line_spacing = LineSpacing::OneAndFifteen,
            "SpacePara15" if parse_true(value) => self.line_spacing = LineSpacing::OneAndHalf,
            "SpacePara2" if parse_true(value) => self.line_spacing = LineSpacing::Double,
            "StyleApply" | "ParaStyleName" => {
                if value == "Numbering 123" {
                    self.numbering = true;
                    self.bullet = false;
                } else if value == "List 1" {
                    self.bullet = true;
                    self.numbering = false;
                } else if let Some(style) = ParagraphStyle::from_style_value(value) {
                    self.style = style;
                }
            }
            "DefaultBullet" if parse_true(value) => {
                self.bullet = true;
                self.numbering = false;
            }
            "DefaultNumbering" if parse_true(value) => {
                self.numbering = true;
                self.bullet = false;
            }
            _ => {}
        }
        Some((key, value))
    }
}

/// Font families from the A6 bundled-font baseline exposed in the ribbon.
pub(crate) const FONT_FAMILIES: [&str; 5] = ["Noto Sans", "Noto Sans Math", "Noto Sans Symbols", "Noto Sans Symbols 2", "STIXGeneral"];

/// Text-colour palette (label, RGB value) without raw colours in screen code.
pub(crate) const TEXT_COLORS: [(&str, i64); 5] =
    [("Black", 0x000000), ("Red", 0xFF0000), ("Blue", 0x0000FF), ("Green", 0x008000), ("Orange", 0xFF8000)];

/// Highlight palette (label, RGB value); "None" sends -1 to clear to transparent.
pub(crate) const HIGHLIGHTS: [(&str, i64); 5] = [("None", -1), ("Yellow", 0xFFFF00), ("Green", 0x00FF00), ("Cyan", 0x00FFFF), ("Pink", 0xFF99CC)];

/// Splits document text into line-by-line fallback items (empty text -> no lines).
pub(crate) fn fallback_lines_from_text(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<String> = text.lines().map(ToOwned::to_owned).collect();
    if lines.is_empty() {
        lines.push(text.to_owned());
    }
    lines
}

/// Bounded read-only outline extraction with explicit truncation flags (no heading semantics).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OutlineExtraction {
    pub(crate) lines: Vec<String>,
    pub(crate) truncated_lines: bool,
    pub(crate) truncated_chars: bool,
}

pub(crate) fn outline_lines_from_text(text: &str) -> OutlineExtraction {
    const MAX_OUTLINE_LINES: usize = 100;
    const MAX_LINE_CHARS: usize = 80;
    let mut lines = Vec::new();
    let mut truncated_lines = false;
    let mut truncated_chars = false;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if lines.len() >= MAX_OUTLINE_LINES {
            truncated_lines = true;
            break;
        }
        if line.chars().count() > MAX_LINE_CHARS {
            truncated_chars = true;
            let mut shortened: String = line.chars().take(MAX_LINE_CHARS - 1).collect();
            shortened.push('…');
            lines.push(shortened);
        } else {
            lines.push(line.to_owned());
        }
    }
    OutlineExtraction { lines, truncated_lines, truncated_chars }
}

fn parse_true(value: &str) -> bool {
    value == "true" || value == "1"
}

fn find_value_valid(value: &str, allow_empty: bool) -> bool {
    value.len() <= 512 && (allow_empty || !value.is_empty()) && !value.chars().any(|c| c == '"' || c == '\\' || c.is_control())
}

fn selection_matches(selection: &str, query: &str) -> bool {
    selection.to_lowercase() == query.to_lowercase()
}

pub(crate) fn search_args(query: &str, backward: bool) -> String {
    format!(
        "{{\"SearchItem.SearchString\":{{\"type\":\"string\",\"value\":\"{query}\"}},\"SearchItem.Backward\":{{\"type\":\"boolean\",\"value\":\"{backward}\"}}}}"
    )
}

pub(crate) fn replace_args(query: &str, replacement: &str, backward: bool, command: u8) -> String {
    format!(
        "{{\"SearchItem.SearchString\":{{\"type\":\"string\",\"value\":\"{query}\"}},\"SearchItem.Backward\":{{\"type\":\"boolean\",\"value\":\"{backward}\"}},\"SearchItem.ReplaceString\":{{\"type\":\"string\",\"value\":\"{replacement}\"}},\"SearchItem.Command\":{{\"type\":\"long\",\"value\":\"{command}\"}}}}"
    )
}

/// The documented graphic callback uses EMPTY when no object is selected.
/// Any other nonempty payload is an object/uncertain selection, not evidence
/// of a plaintext clipboard payload.
fn graphic_selection_active(payload: &str) -> bool {
    let payload = payload.trim();
    !payload.is_empty() && !payload.eq_ignore_ascii_case("EMPTY")
}

/// LOK selection callbacks provide actual semicolon-separated rectangles in
/// document twips. Ignore malformed/incomplete/out-of-bounds geometry; never
/// fabricate a selection rectangle from its text or caret.
fn parse_selection_rectangles(payload: &str) -> Vec<[i32; 4]> {
    payload
        .split(';')
        .take(128)
        .filter_map(|part| {
            let mut values = part.split(',').map(|value| value.trim().parse::<i32>().ok());
            let rect = [values.next()??, values.next()??, values.next()??, values.next()??];
            let [x, y, w, h] = rect;
            (values.next().is_none()
                && x >= 0
                && y >= 0
                && w > 0
                && h > 0
                && x.checked_add(w).is_some_and(|right| right <= 10_000_000)
                && y.checked_add(h).is_some_and(|bottom| bottom <= 10_000_000))
            .then_some(rect)
        })
        .collect()
}

fn parse_caret_position(payload: &str) -> Option<(i32, i32)> {
    let mut parts = payload.split(',').map(str::trim);
    let x = parts.next()?.parse::<i32>().ok()?;
    let y = parts.next()?.parse::<i32>().ok()?;
    (x >= 0 && y >= 0).then_some((x, y))
}

fn parse_numbers(value: &str) -> Vec<u32> {
    value.split(|c: char| !c.is_ascii_digit()).filter(|part| !part.is_empty()).filter_map(|part| part.parse::<u32>().ok()).collect()
}

/// A user-visible warning/error shown in a craft-ui Alert dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) title: String,
    pub(crate) body: String,
}

/// Office-style ribbon tabs (contextual tabs arrive later P3/P4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RibbonTab {
    Home,
    Insert,
    Draw,
    Design,
    Layout,
    References,
    Mailings,
    Review,
    View,
    Help,
}

impl RibbonTab {
    pub(crate) const ALL: [RibbonTab; 10] = [
        RibbonTab::Home,
        RibbonTab::Insert,
        RibbonTab::Draw,
        RibbonTab::Design,
        RibbonTab::Layout,
        RibbonTab::References,
        RibbonTab::Mailings,
        RibbonTab::Review,
        RibbonTab::View,
        RibbonTab::Help,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Home => i18n::t("Home"),
            Self::Insert => i18n::t("Insert"),
            Self::Draw => i18n::t("Draw"),
            Self::Design => i18n::t("Design"),
            Self::Layout => i18n::t("Layout"),
            Self::References => i18n::t("References"),
            Self::Mailings => i18n::t("Mailings"),
            Self::Review => i18n::t("Review"),
            Self::View => i18n::t("View"),
            Self::Help => i18n::t("Help"),
        }
    }
}

/// Tabs of the Word-style Navigation (Find) pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FindPaneTab {
    Headings,
    Pages,
    #[default]
    Results,
}

impl FindPaneTab {
    pub(crate) const ALL: [FindPaneTab; 3] = [FindPaneTab::Headings, FindPaneTab::Pages, FindPaneTab::Results];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Headings => i18n::t("Headings"),
            Self::Pages => i18n::t("Pages"),
            Self::Results => i18n::t("Results"),
        }
    }
}

/// Office-style Backstage (File) pages in the left navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackstagePage {
    Home,
    New,
    Open,
    Recent,
    Info,
    Save,
    SaveAs,
    Print,
    ExportPdf,
    Options,
}

impl BackstagePage {
    pub(crate) const ALL: [BackstagePage; 10] = [
        BackstagePage::Home,
        BackstagePage::New,
        BackstagePage::Open,
        BackstagePage::Recent,
        BackstagePage::Info,
        BackstagePage::Save,
        BackstagePage::SaveAs,
        BackstagePage::Print,
        BackstagePage::ExportPdf,
        BackstagePage::Options,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Home => i18n::t("Home"),
            Self::New => i18n::t("New"),
            Self::Open => i18n::t("Open"),
            Self::Recent => i18n::t("Recent"),
            Self::Info => i18n::t("Info"),
            Self::Save => i18n::t("Save"),
            Self::SaveAs => i18n::t("Save As"),
            Self::Print => i18n::t("Print"),
            Self::ExportPdf => i18n::t("Export PDF"),
            Self::Options => i18n::t("Options"),
        }
    }
}

/// Which path prompt is open in a document window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathPanelKind {
    SaveAs,
    ExportPdf,
}

/// Editable absolute path for Save As / Export PDF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PathPanel {
    pub(crate) overwrite: Option<Box<Overwrite>>,
    pub(crate) kind: PathPanelKind,
    pub(crate) text: String,
}

/// UI origin of a selection, independently of the engine's actual selection.
/// Search/Find, document reads, and keyboard selection still have real LOK
/// selections; only an accepted canvas pointer selection may show the mini bar.
#[derive(Default)]
pub(crate) struct MiniSelectionOrigin {
    gesture: Option<MiniSelectionGesture>,
    pub(crate) anchor: Option<(i32, i32)>,
}

struct MiniSelectionGesture {
    start: (i32, i32),
    moved: bool,
    saw_clear: bool,
    fresh_selection: bool,
}

impl MiniSelectionOrigin {
    pub(crate) fn clear(&mut self) {
        self.gesture = None;
        self.anchor = None;
    }

    pub(crate) fn gesture_active(&self) -> bool {
        self.gesture.is_some()
    }

    pub(crate) fn begin(&mut self, start: (i32, i32), previously_selected: bool) {
        self.anchor = None;
        self.gesture = Some(MiniSelectionGesture { start, moved: false, saw_clear: !previously_selected, fresh_selection: false });
    }

    pub(crate) fn move_to(&mut self, pos: (i32, i32)) {
        if let Some(gesture) = &mut self.gesture {
            gesture.moved |= gesture.start.0.abs_diff(pos.0) > 30 || gesture.start.1.abs_diff(pos.1) > 30;
        }
    }

    pub(crate) fn finish(&mut self, pos: (i32, i32)) {
        self.move_to(pos);
        self.anchor = self.gesture.take().filter(|gesture| gesture.moved || gesture.fresh_selection).map(|_| pos);
    }

    fn selection_changed(&mut self, active: bool) {
        if !active {
            self.anchor = None;
        }
        if let Some(gesture) = &mut self.gesture {
            if active && gesture.saw_clear {
                gesture.fresh_selection = true;
            } else if !active {
                gesture.saw_clear = true;
            }
        }
    }
}

/// Identity of the exact regular PDF file published by the checked export.
/// A missing, replaced, or externally modified file is not our owned preview.
#[derive(Debug, PartialEq, Eq)]
struct PrintPreviewIdentity {
    bytes: u64,
    modified: Option<SystemTime>,
    created: Option<SystemTime>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    ctime: (i64, i64),
}

impl PrintPreviewIdentity {
    fn read(path: &Path) -> Option<Self> {
        let metadata = std::fs::symlink_metadata(path).ok()?;
        if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() < 5 {
            return None;
        }
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Some(Self {
            bytes: metadata.len(),
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            #[cfg(unix)]
            dev: metadata.dev(),
            #[cfg(unix)]
            ino: metadata.ino(),
            #[cfg(unix)]
            ctime: (metadata.ctime(), metadata.ctime_nsec()),
        })
    }
}

#[derive(Debug)]
pub(crate) struct PrintPreviewFile {
    pub(crate) path: PathBuf,
    pub(crate) generated_at: SystemTime,
    pub(crate) stale: bool,
    identity: PrintPreviewIdentity,
}

impl PrintPreviewFile {
    /// Real current file size only if the originally published regular file
    /// is still present and has not been externally replaced or altered.
    pub(crate) fn current_bytes(&self) -> Option<u64> {
        let identity = PrintPreviewIdentity::read(&self.path)?;
        (identity == self.identity).then_some(identity.bytes)
    }

    fn cleanup(self) {
        if self.current_bytes().is_some() {
            let _ = std::fs::remove_file(self.path);
        }
    }
}

/// Ownership of the native fullscreen transition. Borrowed fullscreen must
/// remain untouched when the local Focus view exits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FocusViewport {
    Borrowed,
    Owned { acknowledged: bool },
}

/// A document window owns one engine session (one core process, A4) and its tile grid.
pub(crate) struct DocumentWindow {
    pub(crate) session_id: String,
    pub(crate) viewport_id: egui::ViewportId,
    pub(crate) name: String,
    path: PathBuf,
    session: Session,
    pub(crate) document_width_px: u32,
    pub(crate) document_height_px: u32,
    pub(crate) tiles: Vec<RenderedTile>,
    pub(crate) zoom: f32,
    pub(crate) needs_paint: bool,
    pub(crate) tile_truncated: bool,
    pub(crate) last_edit: Option<Instant>,
    pub(crate) action_panel: Option<PathPanel>,
    pub(crate) active_tab: RibbonTab,
    pub(crate) backstage: Option<BackstagePage>,
    pub(crate) backstage_open_path: String,
    pub(crate) backstage_search: String,
    pub(crate) backstage_favorites: bool,
    pub(crate) close_dialog: bool,
    pub(crate) recovery_dialog: bool,
    pub(crate) dialog: Option<Notice>,
    pub(crate) status: Option<String>,
    pub(crate) core_crashed: bool,
    pub(crate) format: FormatState,
    pub(crate) word_count: Option<u32>,
    pub(crate) char_count: Option<u32>,
    pub(crate) page_number: Option<u32>,
    pub(crate) key_tips: bool,
    pub(crate) text_fallback: bool,
    pub(crate) fallback_lines: Vec<String>,
    pub(crate) fallback_index: usize,
    pub(crate) fallback_scroll_to: Option<usize>,
    pub(crate) caret_position: Option<(i32, i32)>,
    pub(crate) find_open: bool,
    pub(crate) find_replace: bool,
    pub(crate) replace_dialog: bool,
    pub(crate) find_pane_tab: FindPaneTab,
    pub(crate) find_query: String,
    pub(crate) find_replacement: String,
    pub(crate) find_status: Option<String>,
    pub(crate) find_focus_query: bool,
    pub(crate) find_text_focused: bool,
    pub(crate) nav_open: bool,
    pub(crate) nav_show_pages: bool,
    pub(crate) styles_open: bool,
    pub(crate) nav_outline: Vec<String>,
    pub(crate) nav_loaded: bool,
    pub(crate) nav_truncated: bool,
    pub(crate) nav_lines_truncated: bool,
    pub(crate) nav_chars_truncated: bool,
    pub(crate) draft_truncated: bool,
    pub(crate) print_preview: Option<PrintPreviewFile>,
    pub(crate) untitled_seed: Option<PathBuf>,
    pub(crate) prefs: Arc<Mutex<UiPreferences>>,
    pub(crate) file_root: Option<PathBuf>,
    pub(crate) options_page: OptionsPage,
    pub(crate) options_dialog: bool,
    /// Staged Options edits (applied only on OK; Cancel/Escape discards), baseline at open and
    /// the current dialog error so OK can merge only fields changed while other windows edited prefs.
    pub(crate) options_draft: Option<UiPreferences>,
    pub(crate) options_base: Option<UiPreferences>,
    pub(crate) options_error: Option<String>,
    pub(crate) ribbon_collapsed: bool,
    /// This frame’s ribbon navigation owns keyboard input, not the document canvas.
    pub(crate) ribbon_navigation_input: bool,
    pub(crate) ribbon_keyboard_capture: bool,
    /// Scope the adaptive ribbon's pointer gestures through release, including a closed popup.
    pub(crate) ribbon_pointer_input: bool,
    pub(crate) ribbon_pointer_capture: bool,
    /// Temporary reveal for Show tabs only: set when a tab is clicked, cleared on canvas press.
    pub(crate) ribbon_reveal: bool,
    pub(crate) read_only_view: bool,
    pub(crate) focus_mode: bool,
    focus_viewport: Option<FocusViewport>,
    pub(crate) focus_escape_held: bool,
    pub(crate) outline_view: bool,
    pub(crate) draft_view: bool,
    pub(crate) font_dialog: bool,
    pub(crate) paragraph_dialog: bool,
    pub(crate) word_count_dialog: bool,
    pub(crate) has_text_selection: bool,
    pub(crate) has_graphic_selection: bool,
    pub(crate) selection_rectangles: Vec<[i32; 4]>,
    pub(crate) mini_selection: MiniSelectionOrigin,
    pub(crate) zoom_preset: Option<ZoomPreset>,
    pub(crate) zoom_dialog: Option<ZoomDraft>,
    pub(crate) page_geometry: Option<PageGeometry>,
    pub(crate) viewport_page_index: usize,
    /// Physical pages actually intersecting the rendered viewport, not caret pages.
    pub(crate) viewport_visible_pages: Vec<usize>,
    requested_view_page: Option<(usize, PageRect)>,
    pub(crate) zoom_target_page: usize,
    pub(crate) zoom_anchor_requested: bool,
    pub(crate) canvas_scroll_offset: egui::Vec2,
    pub(crate) command_search_open: bool,
    pub(crate) command_search_query: String,
    pub(crate) command_search_focus: bool,
    pub(crate) command_search_pointer_capture: bool,
    pub(crate) command_search_epoch: u64,
    pub(crate) sample_preview: Option<PathBuf>,
    pub(crate) insert_panel: Option<InsertPanel>,
    pub(crate) ruler_open: bool,
    pub(crate) vertical_ruler_open: bool,
    pub(crate) ruler_metrics: Option<RulerMetrics>,
    pub(crate) page_size: Option<PageSize>,
    pub(crate) page_orientation: PageOrientation,
    pub(crate) repaint_requested: bool,
    pub(crate) recovery_draft_present: bool,
    pub(crate) selection_context: SelectionContext,
    pub(crate) activate_once: bool,
    pub(crate) last_title: Option<String>,
}

impl DocumentWindow {
    /// Opens the file through the engine and paints the initial tile grid.
    pub(crate) fn open(
        config: EngineConfig,
        session_id: String,
        path: &Path,
        prefs: Arc<Mutex<UiPreferences>>,
        file_root: Option<PathBuf>,
    ) -> Result<Self, EngineError> {
        let session = Session::open(config, session_id.clone(), path)?;
        Self::from_session(session, session_id, prefs, file_root)
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn open_browsed(
        config: EngineConfig,
        session_id: String,
        selection: &pho_docs_engine::BrowseSelection,
        prefs: Arc<Mutex<UiPreferences>>,
        file_root: Option<PathBuf>,
    ) -> Result<Self, EngineError> {
        let session = Session::open_browsed(config, session_id.clone(), selection)?;
        Self::from_session(session, session_id, prefs, file_root)
    }

    /// Opens an engine-created New blank seed as an untitled document.
    pub(crate) fn open_seed(
        config: EngineConfig,
        session_id: String,
        seed: &Path,
        serial: u64,
        prefs: Arc<Mutex<UiPreferences>>,
        file_root: Option<PathBuf>,
    ) -> Result<Self, EngineError> {
        let session = Session::open_seed(config, session_id.clone(), seed)?;
        let mut document = Self::from_session(session, session_id, prefs, file_root)?;
        document.mark_untitled(seed.to_path_buf(), serial);
        Ok(document)
    }

    fn from_session(
        mut session: Session,
        session_id: String,
        prefs: Arc<Mutex<UiPreferences>>,
        file_root: Option<PathBuf>,
    ) -> Result<Self, EngineError> {
        let info = session.document_info().clone();
        let (width_px, height_px) = match (pixels_for_twips(info.width_twips), pixels_for_twips(info.height_twips)) {
            (Ok(width), Ok(height)) => (width, height),
            (width, height) => {
                let _ = session.close();
                return Err(width.err().or_else(|| height.err()).unwrap_or_else(|| EngineError::InvalidReply("invalid document size".into())));
            }
        };
        let name = session.destination().file_name().and_then(|name| name.to_str()).unwrap_or("Untitled").to_owned();
        let destination = session.destination().to_path_buf();
        let mut document = Self {
            viewport_id: egui::ViewportId::from_hash_of(("pho-docs-document", session_id.as_str())),
            session_id,
            name,
            path: destination,
            session,
            document_width_px: width_px,
            document_height_px: height_px,
            tiles: Vec::new(),
            zoom: 1.0,
            needs_paint: true,
            tile_truncated: false,
            last_edit: None,
            action_panel: None,
            active_tab: RibbonTab::Home,
            backstage: None,
            backstage_open_path: String::new(),
            backstage_search: String::new(),
            backstage_favorites: false,
            close_dialog: false,
            recovery_dialog: false,
            dialog: None,
            status: None,
            core_crashed: false,
            format: FormatState::default(),
            word_count: None,
            char_count: None,
            page_number: None,
            key_tips: false,
            text_fallback: false,
            fallback_lines: Vec::new(),
            fallback_index: 0,
            fallback_scroll_to: None,
            caret_position: None,
            find_open: false,
            find_replace: false,
            replace_dialog: false,
            find_pane_tab: FindPaneTab::Results,
            find_query: String::new(),
            find_replacement: String::new(),
            find_status: None,
            find_focus_query: false,
            find_text_focused: false,
            nav_open: false,
            nav_show_pages: false,
            styles_open: false,
            nav_outline: Vec::new(),
            nav_loaded: false,
            nav_truncated: false,
            nav_lines_truncated: false,
            nav_chars_truncated: false,
            draft_truncated: false,
            print_preview: None,
            untitled_seed: None,
            prefs,
            file_root,
            options_page: OptionsPage::General,
            options_dialog: false,
            options_draft: None,
            options_base: None,
            options_error: None,
            ribbon_collapsed: false,
            ribbon_navigation_input: false,
            ribbon_keyboard_capture: false,
            ribbon_pointer_input: false,
            ribbon_pointer_capture: false,
            ribbon_reveal: false,
            read_only_view: false,
            focus_mode: false,
            focus_viewport: None,
            focus_escape_held: false,
            outline_view: false,
            draft_view: false,
            font_dialog: false,
            paragraph_dialog: false,
            word_count_dialog: false,
            has_text_selection: false,
            has_graphic_selection: false,
            selection_rectangles: Vec::new(),
            mini_selection: MiniSelectionOrigin::default(),
            zoom_preset: None,
            zoom_dialog: None,
            page_geometry: None,
            viewport_page_index: 0,
            viewport_visible_pages: Vec::new(),
            requested_view_page: None,
            zoom_target_page: 0,
            zoom_anchor_requested: false,
            canvas_scroll_offset: egui::Vec2::ZERO,
            command_search_open: false,
            command_search_query: String::new(),
            command_search_focus: false,
            command_search_pointer_capture: false,
            command_search_epoch: 0,
            sample_preview: None,
            insert_panel: None,
            ruler_open: false,
            vertical_ruler_open: false,
            ruler_metrics: None,
            page_size: None,
            page_orientation: if width_px > height_px { PageOrientation::Landscape } else { PageOrientation::Portrait },
            repaint_requested: false,
            recovery_draft_present: false,
            selection_context: SelectionContext::default(),
            activate_once: true,
            last_title: None,
        };
        let autosave = document.autosave_enabled();
        document.session.set_autosave(autosave);
        if let Err(error) = document.refresh_tiles() {
            document.close();
            return Err(error);
        }
        document.recovery_dialog = document.session.recovery_draft_exists();
        document.recovery_draft_present = document.recovery_dialog;
        Ok(document)
    }

    pub(crate) fn destination_display(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    pub(crate) fn destination_path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn version_root(&self) -> &Path {
        self.file_root.as_deref().unwrap_or_else(|| self.state_area_root())
    }

    pub(crate) fn autosave_enabled(&self) -> bool {
        self.prefs.lock().unwrap_or_else(|poison| poison.into_inner()).autosave
    }

    pub(crate) fn can_create_snapshot(&self) -> bool {
        !self.is_untitled() && !self.is_dirty()
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.session.is_dirty()
    }

    pub(crate) fn recovery_draft_exists(&self) -> bool {
        self.recovery_draft_present
    }

    pub(crate) fn state_area_root(&self) -> &Path {
        self.session.state_root()
    }

    /// Document title shown by the window manager and Window menu; `*` marks unsaved edits.
    pub(crate) fn window_title(&self) -> String {
        window_title(&self.name, self.is_dirty())
    }

    pub(crate) fn rendered_extent_px(&self) -> (u32, u32) {
        let mut width = 0_u32;
        let mut height = 0_u32;
        for tile in &self.tiles {
            width = width.max(tile.x_px.saturating_add(tile.width));
            height = height.max(tile.y_px.saturating_add(tile.height));
        }
        (width.max(1), height.max(1))
    }

    /// Paints/refreshes the visible document tile grid from the bridge.
    pub(crate) fn refresh_tiles(&mut self) -> Result<(), EngineError> {
        let tile_size = TILE_PIXELS;
        let cols = self.document_width_px.div_ceil(tile_size);
        let rows = self.document_height_px.div_ceil(tile_size);
        let mut tiles = Vec::new();
        let mut truncated = false;
        self.needs_paint = false;
        'grid: for row in 0..rows {
            for col in 0..cols {
                if tiles.len() >= MAX_TILES {
                    truncated = true;
                    break 'grid;
                }
                let x_px = col.saturating_mul(tile_size);
                let y_px = row.saturating_mul(tile_size);
                let width = self.document_width_px.saturating_sub(x_px).min(tile_size);
                let height = self.document_height_px.saturating_sub(y_px).min(tile_size);
                if width == 0 || height == 0 {
                    continue;
                }
                let x_twips =
                    i32::try_from(i64::from(x_px) * TWIPS_PER_PIXEL).map_err(|_| EngineError::InvalidReply("tile x offset out of range".into()))?;
                let y_twips =
                    i32::try_from(i64::from(y_px) * TWIPS_PER_PIXEL).map_err(|_| EngineError::InvalidReply("tile y offset out of range".into()))?;
                let reply = self.session.forward(BridgeRequest::PaintTile { width, height, x_twips, y_twips })?;
                self.apply_events(reply.events);
                let tile = reply.tile.ok_or_else(|| EngineError::InvalidReply("tile reply is missing pixels".into()))?;
                if tile.width != width || tile.height != height {
                    return Err(EngineError::InvalidReply("tile dimensions do not match request".into()));
                }
                let pixels = tile_rgba(&tile, width, height)?;
                tiles.push(RenderedTile { x_px, y_px, width, height, pixels, texture: None });
            }
        }
        self.tiles = tiles;
        self.tile_truncated = truncated;
        self.refresh_page_geometry()?;
        Ok(())
    }

    fn invalidate_page_geometry(&mut self) {
        self.page_geometry = None;
        self.viewport_visible_pages.clear();
        self.requested_view_page = None;
    }

    fn refresh_page_geometry(&mut self) -> Result<(), EngineError> {
        self.invalidate_page_geometry();
        let reply = match self.session.forward(BridgeRequest::PageGeometry) {
            Ok(reply) => reply,
            // An older protocol-1 bridge does not know this optional query.
            Err(EngineError::Bridge { code, .. }) if code == "unknown_request" || code == "unsupported" => {
                self.clear_zoom_preset();
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let invalidated_during_query = reply
            .events
            .iter()
            .any(|BridgeEvent::Callback { kind, .. }| kind == "LOK_CALLBACK_DOCUMENT_SIZE_CHANGED" || kind == "LOK_CALLBACK_INVALIDATE_TILES");
        self.apply_events(reply.events);
        let BridgeResponse::PageGeometry { geometry } = reply.response else {
            return Err(EngineError::InvalidReply("unexpected page geometry reply".into()));
        };
        if let Some(geometry) = geometry {
            if !geometry.is_valid() || self.tile_truncated {
                // An invalid optional geometry snapshot cannot change zoom,
                // but must not cause recovery/reopen of a valid unsaved edit.
                self.clear_zoom_preset();
                return Ok(());
            }
            if !invalidated_during_query
                && pixels_for_twips(i64::from(geometry.width_twips))? == self.document_width_px
                && pixels_for_twips(i64::from(geometry.height_twips))? == self.document_height_px
            {
                self.viewport_page_index = self.viewport_page_index.min(geometry.pages.len() - 1);
                self.zoom_target_page = self.zoom_target_page.min(geometry.pages.len() - 1);
                self.page_geometry = Some(geometry);
            }
        } else {
            self.clear_zoom_preset();
        }
        Ok(())
    }

    pub(crate) fn target_page(&self) -> Option<PageRect> {
        self.page_geometry.as_ref()?.pages.get(self.zoom_target_page).copied()
    }

    /// Determine the page most visible in the actual rendered viewport, not
    /// Writer's getPart (always zero) or an assumed equal-height page index.
    pub(crate) fn observe_visible_page(&mut self, canvas: egui::Rect, visible: egui::Rect) -> bool {
        let mut pages_in_view = Vec::new();
        if let Some(geometry) = &self.page_geometry {
            let scale = self.zoom / TWIPS_PER_PIXEL as f32;
            let mut best = 0.0;
            for (index, page) in geometry.pages.iter().enumerate() {
                let rect = egui::Rect::from_min_size(
                    canvas.min + egui::vec2(page.x as f32, page.y as f32) * scale,
                    egui::vec2(page.width as f32, page.height as f32) * scale,
                )
                .intersect(visible);
                if rect.is_positive() {
                    pages_in_view.push(index);
                    if rect.area() > best {
                        best = rect.area();
                        self.viewport_page_index = index;
                    }
                }
            }
        }
        if self.viewport_visible_pages == pages_in_view {
            return false;
        }
        self.viewport_visible_pages = pages_in_view;
        true
    }

    /// A physical-page row requests display only, never a caret or UNO move.
    pub(crate) fn request_view_page(&mut self, index: usize, page: PageRect) {
        if self.page_geometry.as_ref().and_then(|g| g.pages.get(index)).copied() == Some(page) {
            self.requested_view_page = Some((index, page));
        }
    }

    pub(crate) fn take_view_page_request(&mut self) -> Option<(usize, PageRect)> {
        let (index, page) = self.requested_view_page.take()?;
        (self.page_geometry.as_ref()?.pages.get(index).copied() == Some(page)).then_some((index, page))
    }

    fn apply_events(&mut self, events: Vec<BridgeEvent>) {
        for BridgeEvent::Callback { kind, payload } in events {
            if kind == "LOK_CALLBACK_DOCUMENT_SIZE_CHANGED" || kind == "LOK_CALLBACK_INVALIDATE_TILES" {
                self.invalidate_page_geometry();
            }
            if kind == "LOK_CALLBACK_STATE_CHANGED" {
                self.apply_state_payload(&payload);
            }
            if kind == "LOK_CALLBACK_INVALIDATE_VISIBLE_CURSOR"
                && let Some((x, y)) = parse_caret_position(&payload)
            {
                self.caret_position = Some((x, y));
            }
            if kind == "LOK_CALLBACK_TEXT_SELECTION" {
                // The observed LOK transition from a graphic to text emits
                // GraphicSelection EMPTY before a fresh TextSelection.
                // Do not store a late text receipt while an object is active:
                // an EMPTY graphic receipt alone must not revive stale text.
                let rectangles = if self.has_graphic_selection { Vec::new() } else { parse_selection_rectangles(&payload) };
                let active = !rectangles.is_empty();
                self.mini_selection.selection_changed(active);
                if rectangles != self.selection_rectangles {
                    self.selection_rectangles = rectangles;
                    self.repaint_requested = true;
                }
                if active != self.has_text_selection {
                    self.has_text_selection = active;
                    self.repaint_requested = true;
                }
            }
            if kind == "LOK_CALLBACK_GRAPHIC_SELECTION" {
                let active = graphic_selection_active(&payload);
                if self.has_graphic_selection != active {
                    self.has_graphic_selection = active;
                    self.repaint_requested = true;
                }
                if active {
                    // Object selection is not a plaintext selection. Do not
                    // expose unsupported contextual commands or retain stale
                    // text selection geometry when the object takes over.
                    self.clear_text_selection();
                }
            }
            if kind == "LOK_CALLBACK_DOCUMENT_SIZE_CHANGED" {
                let sizes = parse_numbers(&payload);
                if let [width_twips, height_twips] = sizes.as_slice()
                    && *width_twips > 0
                    && *height_twips > 0
                    && *width_twips <= 1_000_000
                    && *height_twips <= 1_000_000
                    && let (Ok(width), Ok(height)) = (pixels_for_twips(i64::from(*width_twips)), pixels_for_twips(i64::from(*height_twips)))
                    && (width != self.document_width_px || height != self.document_height_px)
                {
                    self.document_width_px = width;
                    self.document_height_px = height;
                    self.tiles.clear();
                    self.tile_truncated = false;
                    self.needs_paint = true;
                    self.repaint_requested = true;
                }
            }
            if kind == "LOK_CALLBACK_RULER_UPDATE" {
                let next = RulerMetrics::parse(&payload);
                if next != self.ruler_metrics {
                    self.ruler_metrics = next;
                    self.needs_paint = true;
                    self.repaint_requested = true;
                }
            }
            if kind.contains("INVALIDATE") || kind.contains("SELECTION") || kind.contains("DOCUMENT") || kind == "LOK_CALLBACK_STATE_CHANGED" {
                self.needs_paint = true;
            }
        }
    }

    fn apply_state_payload(&mut self, payload: &str) {
        let Some((key, value)) = self.format.apply_state_payload(payload) else { return };
        match key {
            "StateWordCount" => {
                let numbers = parse_numbers(value);
                self.word_count = numbers.first().copied();
                self.char_count = numbers.get(1).copied();
            }
            "StatePageNumber" => {
                self.page_number = parse_numbers(value).first().copied();
            }
            _ => {}
        }
    }

    pub(crate) fn mark_edited(&mut self) {
        self.invalidate_page_geometry();
        self.invalidate_print_preview();
        self.mini_selection.clear();
        if self.text_fallback {
            self.leave_text_fallback();
        }
        self.session.mark_dirty();
        self.last_edit = Some(Instant::now());
        self.nav_loaded = false;
        self.nav_outline.clear();
        self.nav_truncated = false;
        self.nav_lines_truncated = false;
        self.nav_chars_truncated = false;
        self.needs_paint = true;
    }

    /// Relays plain text or committed IME text through `postWindowExtTextInputEvent`.
    pub(crate) fn insert_text(&mut self, text: &str) -> Result<(), EngineError> {
        if text.is_empty() {
            return Ok(());
        }
        for chunk in utf8_chunks(text, MAX_EXT_TEXT_BYTES.min(4000)) {
            let reply = self.session.forward(BridgeRequest::ExtTextInput { event: ExtTextInputKind::Input, text: chunk.to_owned() })?;
            let events = expect_accepted(reply)?;
            self.apply_events(events);
            let reply = self.session.forward(BridgeRequest::ExtTextInput { event: ExtTextInputKind::End, text: String::new() })?;
            let events = expect_accepted(reply)?;
            self.apply_events(events);
        }
        self.mark_edited();
        Ok(())
    }

    /// Relays one non-text key (Backspace, Delete, arrows, Enter, ...) with a VCL key code and modifier flags.
    pub(crate) fn send_key(&mut self, event: KeyEventKind, key_code: u32, edits: bool, modifiers: u32) -> Result<(), EngineError> {
        if event == KeyEventKind::KeyInput {
            self.mini_selection.clear();
        }
        let reply = self.session.forward(BridgeRequest::Key { event, char_code: 0, key_code, modifiers })?;
        let events = expect_accepted(reply)?;
        self.apply_events(events);
        if edits && event == KeyEventKind::KeyInput {
            self.mark_edited();
        } else {
            self.needs_paint = true;
        }
        Ok(())
    }

    pub(crate) fn send_mouse(&mut self, event: MouseEventKind, x: i32, y: i32, count: i32, button: i32, modifiers: i32) -> Result<(), EngineError> {
        let reply = self.session.forward(BridgeRequest::Mouse { event, x, y, count, button, modifiers })?;
        let events = expect_accepted(reply)?;
        self.apply_events(events);
        self.needs_paint = true;
        Ok(())
    }

    /// Relays one allowlisted `.uno:*` command (Copy/Cut/Undo/Redo/SelectAll/Bold/Italic/Underline).
    pub(crate) fn send_command(&mut self, command: &str, args: Option<String>) -> Result<(), EngineError> {
        if matches!(command, ".uno:ExecuteSearch" | ".uno:SelectAll") {
            self.mini_selection.clear();
        }
        let reply = self.session.forward(BridgeRequest::Command { command: command.to_owned(), args })?;
        let events = expect_accepted(reply)?;
        self.apply_events(events);
        if is_mutating_command(command) {
            self.mark_edited();
        } else {
            self.needs_paint = true;
        }
        Ok(())
    }

    fn refresh_geometry(&mut self) -> Result<(), EngineError> {
        let info = self.session.document_info().clone();
        let width = pixels_for_twips(info.width_twips)?;
        let height = pixels_for_twips(info.height_twips)?;
        self.document_width_px = width;
        self.document_height_px = height;
        self.invalidate_page_geometry();
        self.tiles.clear();
        self.needs_paint = true;
        self.refresh_tiles()
    }

    /// Reads the current selection and applies bridge events returned with the State reply.
    fn read_selection(&mut self) -> Result<(String, bool), EngineError> {
        let (selection, truncated, events) = self.session.selection_text_with_events()?;
        self.apply_events(events);
        Ok((selection, truncated))
    }

    fn clear_text_selection(&mut self) {
        if self.has_text_selection || !self.selection_rectangles.is_empty() {
            self.repaint_requested = true;
        }
        self.has_text_selection = false;
        self.selection_rectangles.clear();
        self.mini_selection.clear();
    }

    /// Reads the visible selection for OS Copy/Cut, rejecting an oversized/truncated selection.
    pub(crate) fn selected_text(&mut self) -> Result<Option<String>, EngineError> {
        let (selection, truncated) = self.read_selection()?;
        if selection.is_empty() {
            self.clear_text_selection();
            return Ok(None);
        }
        if truncated || selection.len() >= MAX_SELECTION_BYTES {
            return Err(EngineError::InvalidDocument("selection is too large to copy safely".into()));
        }
        Ok(Some(selection))
    }

    /// Runs the allowlisted Copy/Cut command after the caller has saved the selection to the OS clipboard.
    pub(crate) fn finish_clipboard_command(&mut self, cut: bool) -> Result<(), EngineError> {
        self.send_command(if cut { ".uno:Cut" } else { ".uno:Copy" }, None)
    }

    /// Inserts pasted plain text with a size and NUL check; HTML/RTF never enters as markup.
    pub(crate) fn paste_clipboard_text(&mut self, text: &str) -> Result<(), EngineError> {
        if text.is_empty() {
            return Ok(());
        }
        if text.len() > MAX_CLIPBOARD_TEXT_BYTES {
            return Err(EngineError::InvalidDocument("clipboard text exceeds the 1 MiB paste cap".into()));
        }
        if text.contains('\0') {
            return Err(EngineError::InvalidDocument("clipboard text contains NUL".into()));
        }
        self.insert_text(text)
    }

    /// Explicitly restores the recovery draft into the editor (core reopened from the draft).
    pub(crate) fn restore_recovery_draft(&mut self) -> Result<(), EngineError> {
        if !self.session.restore_draft()? {
            return Err(EngineError::InvalidDocument("no recovery draft is available".into()));
        }
        self.invalidate_print_preview();
        self.clear_text_selection();
        self.has_graphic_selection = false;
        self.recovery_dialog = false;
        self.recovery_draft_present = true;
        self.last_edit = None;
        self.core_crashed = false;
        self.refresh_geometry()?;
        self.status = Some(i18n::t("Recovery draft restored").to_owned());
        Ok(())
    }

    pub(crate) fn discard_recovery_draft(&mut self) -> Result<(), EngineError> {
        self.session.discard_draft()?;
        self.recovery_dialog = false;
        self.recovery_draft_present = false;
        self.status = Some(i18n::t("Recovery draft discarded").to_owned());
        Ok(())
    }

    pub(crate) fn toggle_bold(&mut self) -> Result<(), EngineError> {
        let value = !self.format.bold;
        self.send_command(".uno:Bold", Some(bool_args("Bold", value)))?;
        self.format.bold = value;
        Ok(())
    }

    pub(crate) fn toggle_italic(&mut self) -> Result<(), EngineError> {
        let value = !self.format.italic;
        self.send_command(".uno:Italic", Some(bool_args("Italic", value)))?;
        self.format.italic = value;
        Ok(())
    }

    pub(crate) fn toggle_underline(&mut self) -> Result<(), EngineError> {
        let value = !self.format.underline;
        self.send_command(".uno:Underline", Some(bool_args("Underline", value)))?;
        self.format.underline = value;
        Ok(())
    }

    pub(crate) fn toggle_strikeout(&mut self) -> Result<(), EngineError> {
        let value = !self.format.strikeout;
        self.send_command(".uno:Strikeout", Some(bool_args("Strikeout", value)))?;
        self.format.strikeout = value;
        Ok(())
    }

    pub(crate) fn set_font_name(&mut self, name: &'static str) -> Result<(), EngineError> {
        self.send_command(".uno:CharFontName", Some(string_args("CharFontName.FamilyName", name)))?;
        self.format.font_name = name;
        Ok(())
    }

    pub(crate) fn grow_font(&mut self) -> Result<(), EngineError> {
        self.send_command(".uno:Grow", None)
    }

    pub(crate) fn shrink_font(&mut self) -> Result<(), EngineError> {
        self.send_command(".uno:Shrink", None)
    }

    pub(crate) fn set_font_color(&mut self, label: &'static str, value: i64) -> Result<(), EngineError> {
        self.send_command(".uno:FontColor", Some(long_args("FontColor", value)))?;
        self.format.text_color = label;
        Ok(())
    }

    pub(crate) fn set_highlight(&mut self, label: &'static str, value: i64) -> Result<(), EngineError> {
        self.send_command(".uno:CharBackColor", Some(long_args("CharBackColor", value)))?;
        self.format.highlight = label;
        Ok(())
    }

    pub(crate) fn set_alignment(&mut self, alignment: Alignment) -> Result<(), EngineError> {
        self.send_command(alignment.command(), None)?;
        self.format.alignment = alignment;
        Ok(())
    }

    /// Adds a bullet list; list removal is intentionally not exposed (RemoveBullets is
    /// crash-prone in the pinned LOK build). The ribbon renders this as a non-toggle action.
    pub(crate) fn toggle_bullet(&mut self) -> Result<(), EngineError> {
        self.send_command(".uno:DefaultBullet", None)?;
        self.format.bullet = true;
        self.format.numbering = false;
        Ok(())
    }

    /// Adds a numbered list using the bundled "Numbering 123" list style; removal is not exposed.
    pub(crate) fn toggle_numbering(&mut self) -> Result<(), EngineError> {
        let args = style_apply_args("Numbering 123", "NumberingStyles");
        self.send_command(".uno:StyleApply", Some(args))?;
        self.format.numbering = true;
        self.format.bullet = false;
        Ok(())
    }

    pub(crate) fn apply_paragraph_style(&mut self, style: ParagraphStyle) -> Result<(), EngineError> {
        let args = style_apply_args(style.style_name(), "ParagraphStyles");
        self.send_command(".uno:StyleApply", Some(args))?;
        self.format.style = style;
        Ok(())
    }

    pub(crate) fn apply_line_spacing(&mut self, spacing: LineSpacing) -> Result<(), EngineError> {
        self.send_command(spacing.command(), None)?;
        self.format.line_spacing = spacing;
        Ok(())
    }

    pub(crate) fn toggle_subscript(&mut self) -> Result<(), EngineError> {
        let value = !self.format.subscript;
        self.send_command(".uno:SubScript", None)?;
        self.format.subscript = value;
        if value {
            self.format.superscript = false;
        }
        Ok(())
    }

    pub(crate) fn toggle_superscript(&mut self) -> Result<(), EngineError> {
        let value = !self.format.superscript;
        self.send_command(".uno:SuperScript", None)?;
        self.format.superscript = value;
        if value {
            self.format.subscript = false;
        }
        Ok(())
    }

    pub(crate) fn adjust_indent(&mut self, increase: bool) -> Result<(), EngineError> {
        self.send_command(if increase { ".uno:IncrementIndent" } else { ".uno:DecrementIndent" }, None)
    }

    pub(crate) fn hanging_indent(&mut self) -> Result<(), EngineError> {
        self.send_command(".uno:HangingIndent", None)
    }

    pub(crate) fn adjust_paragraph_spacing(&mut self, increase: bool) -> Result<(), EngineError> {
        self.send_command(if increase { ".uno:ParaspaceIncrease" } else { ".uno:ParaspaceDecrease" }, None)
    }

    pub(crate) fn toggle_formatting_marks(&mut self) -> Result<(), EngineError> {
        let value = !self.format.control_codes;
        self.send_command(".uno:ControlCodes", None)?;
        self.format.control_codes = value;
        Ok(())
    }

    /// Clears direct character/paragraph formatting via LOK `ResetAttributes`.
    pub(crate) fn clear_formatting(&mut self) -> Result<(), EngineError> {
        self.send_command(".uno:ResetAttributes", None)?;
        let style = self.format.style;
        let control_codes = self.format.control_codes;
        self.format = FormatState { style, control_codes, ..FormatState::default() };
        Ok(())
    }

    fn collapse_page_style_selection(&mut self) -> Result<(), EngineError> {
        let (selection, _) = self.read_selection()?;
        if !selection.is_empty() {
            self.send_key(KeyEventKind::KeyInput, 0x0402, false, 0)?;
            self.send_key(KeyEventKind::KeyUp, 0x0402, false, 0)?;
        }
        Ok(())
    }

    /// Changes page orientation on the current page style via strict `.uno:Orientation`
    /// `isLandscape` boolean, preserving the current paper size.
    pub(crate) fn set_page_orientation(&mut self, orientation: PageOrientation) -> Result<(), EngineError> {
        self.collapse_page_style_selection()?;
        let landscape = orientation == PageOrientation::Landscape;
        self.send_command(".uno:Orientation", Some(bool_args("isLandscape", landscape)))?;
        self.page_orientation = orientation;
        self.status = Some(match orientation {
            PageOrientation::Portrait => i18n::t("Portrait orientation applied").to_owned(),
            PageOrientation::Landscape => i18n::t("Landscape orientation applied").to_owned(),
        });
        Ok(())
    }

    /// Changes paper size and re-applies the tracked orientation so LOK cannot leave a
    /// landscape-labelled style with portrait dimensions (or vice versa).
    pub(crate) fn set_page_size(&mut self, size: PageSize) -> Result<(), EngineError> {
        self.collapse_page_style_selection()?;
        self.send_command(".uno:AttributePageSize", Some(paper_format_args(size.code())))?;
        self.page_size = Some(size);
        self.send_command(".uno:Orientation", Some(bool_args("isLandscape", self.page_orientation == PageOrientation::Landscape)))?;
        self.status = Some(i18n::tf("Page size set to {size}", &[("size", i18n::t(size.label()))]));
        Ok(())
    }

    pub(crate) fn toggle_ruler(&mut self) {
        self.ruler_open = !self.ruler_open;
    }

    pub(crate) fn toggle_vertical_ruler(&mut self) {
        self.vertical_ruler_open = !self.vertical_ruler_open;
    }

    pub(crate) fn qat_commands(&self) -> Vec<crate::commands::CommandId> {
        let guard = self.prefs.lock().unwrap_or_else(|poison| poison.into_inner());
        guard.qat.clone()
    }

    pub(crate) fn apply_default_preferences(&mut self) {
        let ruler_default = {
            let guard = self.prefs.lock().unwrap_or_else(|poison| poison.into_inner());
            guard.ruler_default
        };
        if ruler_default {
            self.ruler_open = true;
        }
    }

    pub(crate) fn open_command_search(&mut self) {
        self.backstage = None;
        self.action_panel = None;
        self.close_find();
        self.command_search_open = true;
        self.command_search_epoch = self.command_search_epoch.wrapping_add(1);
        self.command_search_query.clear();
        self.command_search_focus = true;
    }

    pub(crate) fn close_command_search(&mut self) {
        self.command_search_open = false;
        self.command_search_focus = false;
    }

    #[cfg(test)]
    pub(crate) fn toggle_ribbon(&mut self) {
        self.ribbon_collapsed = !self.ribbon_collapsed;
    }

    pub(crate) fn set_zoom_preset(&mut self, preset: ZoomPreset) {
        if self.page_geometry.is_none() {
            self.status = Some(i18n::t("Page geometry is unavailable; use manual zoom.").to_owned());
            return;
        }
        self.zoom_target_page = self.viewport_page_index;
        self.zoom_anchor_requested = true;
        self.zoom_preset = Some(preset);
    }

    pub(crate) fn clear_zoom_preset(&mut self) {
        self.zoom_preset = None;
        self.zoom_anchor_requested = false;
    }

    pub(crate) fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        self.clear_zoom_preset();
    }

    pub(crate) fn open_insert_table(&mut self) {
        self.insert_panel = Some(InsertPanel::Table { rows: "2".into(), columns: "3".into() });
    }

    pub(crate) fn open_insert_picture(&mut self) {
        self.insert_panel = Some(InsertPanel::Picture { path: String::new() });
    }

    pub(crate) fn close_insert_panel(&mut self) {
        self.insert_panel = None;
    }

    pub(crate) fn insert_table(&mut self, columns: u32, rows: u32) -> Result<(), EngineError> {
        if !(1..=20).contains(&columns) || !(1..=20).contains(&rows) {
            return Err(EngineError::InvalidDocument("table columns and rows must be 1..=20".into()));
        }
        self.send_command(".uno:InsertTable", Some(table_args(columns, rows)))?;
        self.status = Some(i18n::t("Table inserted").to_owned());
        Ok(())
    }

    pub(crate) fn insert_picture(&mut self, path: &Path) -> Result<(), EngineError> {
        let session_dir = self.session.session_dir();
        let Some(dir_text) = session_dir.to_str() else {
            return Err(EngineError::InvalidDocument("image destination path is not UTF-8".into()));
        };
        if !session_dir.is_absolute() || dir_text.chars().any(|c| c.is_control() || c == '"' || c == '\\') {
            return Err(EngineError::InvalidDocument("image destination path contains unsupported characters".into()));
        }
        let imported = self.session.import_image(path)?;
        let Some(raw) = imported.to_str() else {
            let _ = std::fs::remove_file(&imported);
            return Err(EngineError::InvalidDocument("image path is not UTF-8".into()));
        };
        if raw.chars().any(|c| c.is_control() || c == '"' || c == '\\') {
            let _ = std::fs::remove_file(&imported);
            return Err(EngineError::InvalidDocument("image path contains unsupported characters".into()));
        }
        if let Err(error) = self.send_command(".uno:InsertGraphic", Some(string_args("FileName", raw))) {
            let _ = std::fs::remove_file(&imported);
            return Err(error);
        }
        self.status = Some(i18n::t("Picture inserted").to_owned());
        Ok(())
    }

    pub(crate) fn toggle_key_tips(&mut self) {
        self.key_tips = !self.key_tips;
    }

    pub(crate) fn open_find(&mut self, replace: bool) {
        self.mini_selection.clear();
        if self.read_only_view || self.focus_mode || self.outline_view || self.draft_view {
            self.close_find();
            return;
        }
        self.backstage = None;
        self.action_panel = None;
        self.close_command_search();
        self.find_replace = replace;
        self.replace_dialog = replace;
        self.find_open = !replace;
        self.find_pane_tab = FindPaneTab::Results;
        self.find_focus_query = true;
        self.find_status = None;
        self.find_text_focused = false;
    }

    pub(crate) fn close_find(&mut self) {
        self.find_open = false;
        self.find_replace = false;
        self.replace_dialog = false;
        self.find_status = None;
        self.find_focus_query = false;
        self.find_text_focused = false;
    }

    fn query_checked(&self) -> Result<String, EngineError> {
        if !find_value_valid(&self.find_query, false) {
            return Err(EngineError::InvalidDocument("find text must be 1..=512 bytes with no quotes, backslashes or control characters".into()));
        }
        Ok(self.find_query.clone())
    }

    fn replacement_checked(&self) -> Result<String, EngineError> {
        if !find_value_valid(&self.find_replacement, true) {
            return Err(EngineError::InvalidDocument(
                "replacement must be at most 512 bytes with no quotes, backslashes or control characters".into(),
            ));
        }
        Ok(self.find_replacement.clone())
    }

    /// Reads the current selection for search matching without the clipboard-copy 256 KiB cap.
    fn selection_for_search(&mut self) -> Result<Option<String>, EngineError> {
        let (selection, truncated) = self.read_selection()?;
        if truncated || selection.is_empty() {
            return Ok(None);
        }
        Ok(Some(selection))
    }

    /// Runs LOK's allowlisted `.uno:ExecuteSearch` find next/previous; true when a match is selected.
    pub(crate) fn find_next(&mut self, backward: bool) -> Result<bool, EngineError> {
        let query = self.query_checked()?;
        let args = search_args(&query, backward);
        self.send_command(".uno:ExecuteSearch", Some(args))?;
        let found = self.selection_for_search()?.is_some_and(|selection| selection_matches(&selection, &query));
        self.find_status = Some(if found { i18n::t("Match found").to_owned() } else { i18n::t("No matches").to_owned() });
        Ok(found)
    }

    /// Replaces the current match (or selects and replaces the next match).
    pub(crate) fn replace_current(&mut self) -> Result<bool, EngineError> {
        let query = self.query_checked()?;
        let replacement = self.replacement_checked()?;
        let already = self.selection_for_search()?.is_some_and(|selection| selection_matches(&selection, &query));
        if !already && !self.find_next(false)? {
            return Ok(false);
        }
        let args = replace_args(&query, &replacement, false, 2);
        self.send_command(".uno:ExecuteSearch", Some(args))?;
        self.mark_edited();
        self.find_status = Some(i18n::t("Replaced 1 match").to_owned());
        Ok(true)
    }

    pub(crate) fn replace_all(&mut self) -> Result<(), EngineError> {
        let query = self.query_checked()?;
        let replacement = self.replacement_checked()?;
        let args = replace_args(&query, &replacement, false, 3);
        self.send_command(".uno:ExecuteSearch", Some(args))?;
        self.mark_edited();
        self.find_status = Some(i18n::t("Replaced all matches").to_owned());
        Ok(())
    }

    /// Loads document text into the AccessKit text fallback view. The bounded State read may
    /// return a truncated prefix (accepted for read-only fallback); SelectAll is always collapsed
    /// and the last known caret position is restored with a mouse click when available.
    fn read_bounded_document_text(&mut self) -> Result<(String, bool), EngineError> {
        let restore_caret = self.caret_position;
        self.send_command(".uno:SelectAll", None)?;
        let read = self.read_selection();
        let collapse = self.send_key(KeyEventKind::KeyInput, 0x0402, false, 0).and_then(|_| self.send_key(KeyEventKind::KeyUp, 0x0402, false, 0));
        if let Some((x, y)) = restore_caret {
            let _ = self.send_mouse(MouseEventKind::ButtonDown, x, y, 1, 0, 0);
            let _ = self.send_mouse(MouseEventKind::ButtonUp, x, y, 1, 0, 0);
        }
        let (text, truncated) = read?;
        collapse?;
        Ok((text, truncated))
    }

    pub(crate) fn load_text_fallback(&mut self) -> Result<(), EngineError> {
        let (text, _truncated) = self.read_bounded_document_text()?;
        self.fallback_lines = fallback_lines_from_text(&text);
        self.fallback_index = 0;
        self.fallback_scroll_to = Some(0);
        self.text_fallback = true;
        self.outline_view = false;
        self.draft_view = false;
        self.needs_paint = true;
        Ok(())
    }

    /// Toggles the read-only bounded text Draft view; no fake layout is claimed.
    pub(crate) fn toggle_draft_view(&mut self) -> Result<(), EngineError> {
        if self.draft_view {
            self.draft_view = false;
            self.draft_truncated = false;
            self.fallback_lines.clear();
            self.fallback_index = 0;
            self.fallback_scroll_to = None;
            return Ok(());
        }
        let (text, truncated) = self.read_bounded_document_text()?;
        self.fallback_lines = fallback_lines_from_text(&text);
        self.fallback_index = 0;
        self.fallback_scroll_to = Some(0);
        self.draft_truncated = truncated;
        self.draft_view = true;
        self.outline_view = false;
        self.text_fallback = false;
        self.needs_paint = true;
        Ok(())
    }

    /// Only take ownership when the host reports an actual windowed viewport.
    /// Native winit/WM restores its own prior mode/position; do not fabricate
    /// geometry, or unset a pre-existing externally owned fullscreen state.
    pub(crate) fn sync_focus_viewport(&mut self, ctx: &egui::Context, fullscreen: Option<bool>) {
        if !self.focus_mode {
            if matches!(self.focus_viewport.take(), Some(FocusViewport::Owned { .. })) {
                ctx.send_viewport_cmd_to(self.viewport_id, egui::ViewportCommand::Fullscreen(false));
            }
            return;
        }
        match (self.focus_viewport, fullscreen) {
            (None, Some(false)) => {
                self.focus_viewport = Some(FocusViewport::Owned { acknowledged: false });
                ctx.send_viewport_cmd_to(self.viewport_id, egui::ViewportCommand::Fullscreen(true));
            }
            (None, Some(true)) => self.focus_viewport = Some(FocusViewport::Borrowed),
            (Some(FocusViewport::Owned { acknowledged: false }), Some(true)) => {
                self.focus_viewport = Some(FocusViewport::Owned { acknowledged: true });
            }
            (Some(FocusViewport::Borrowed | FocusViewport::Owned { acknowledged: true }), Some(false)) => {
                // The host already left fullscreen (e.g. system controls). Do
                // not fight it by issuing another Fullscreen or restoring twice.
                self.focus_viewport = None;
                self.focus_mode = false;
                ctx.request_repaint();
            }
            _ => {}
        }
    }

    /// Exits any auxiliary view (Read/Focus/Outline/Draft); returns whether one was active.
    pub(crate) fn exit_auxiliary_views(&mut self) -> bool {
        let active = self.read_only_view || self.focus_mode || self.outline_view || self.draft_view;
        if self.draft_view {
            self.draft_view = false;
            self.draft_truncated = false;
            self.fallback_lines.clear();
            self.fallback_index = 0;
            self.fallback_scroll_to = None;
        }
        self.read_only_view = false;
        self.focus_mode = false;
        self.outline_view = false;
        active
    }

    /// Toggles the bounded read-only Outline view (truthful text outline, no fake heading jump).
    pub(crate) fn toggle_outline_view(&mut self) -> Result<(), EngineError> {
        if self.outline_view {
            self.outline_view = false;
            return Ok(());
        }
        self.refresh_navigation_outline()?;
        self.outline_view = true;
        self.draft_view = false;
        self.text_fallback = false;
        Ok(())
    }

    pub(crate) fn leave_text_fallback(&mut self) {
        self.text_fallback = false;
        self.fallback_lines.clear();
        self.fallback_index = 0;
        self.fallback_scroll_to = None;
    }

    pub(crate) fn set_fallback_index(&mut self, index: usize) {
        if self.fallback_lines.is_empty() {
            return;
        }
        let next = index.min(self.fallback_lines.len() - 1);
        if next != self.fallback_index {
            self.fallback_index = next;
            self.fallback_scroll_to = Some(next);
        }
    }

    pub(crate) fn move_fallback(&mut self, page: bool, delta: i32) {
        let len = self.fallback_lines.len();
        if len == 0 {
            return;
        }
        let step = if page { 10 } else { 1 };
        let next = if delta < 0 { self.fallback_index.saturating_sub(step) } else { self.fallback_index.saturating_add(step) };
        self.set_fallback_index(next);
    }

    /// Opens a Backstage (File) page and prepares its path field when needed.
    /// Options is a modal dialog over the editor (Word flow), not a Backstage page.
    pub(crate) fn open_backstage(&mut self, page: BackstagePage) {
        self.mini_selection.clear();
        if page == BackstagePage::Options {
            self.open_options_dialog();
            return;
        }
        // Save is a File rail command, not a separate editor destination.
        // On failure keep the originating page (and its available Save As
        // route); on success retire Backstage only after the real save.
        if page == BackstagePage::Save {
            if self.is_untitled() {
                self.open_backstage(BackstagePage::SaveAs);
            } else {
                match self.save() {
                    Ok(_) => self.leave_backstage(),
                    Err(error) => {
                        self.handle_error(error);
                    }
                }
            }
            return;
        }
        self.backstage = Some(page);
        self.prepare_backstage_page(page);
    }

    pub(crate) fn open_options_dialog(&mut self) {
        self.backstage = None;
        self.action_panel = None;
        self.close_command_search();
        let current = self.prefs.lock().unwrap_or_else(|poison| poison.into_inner()).clone();
        self.options_base = Some(current.clone());
        self.options_draft = Some(current);
        self.options_error = None;
        self.options_dialog = true;
    }

    pub(crate) fn cancel_options_dialog(&mut self) {
        self.options_dialog = false;
        self.options_draft = None;
        self.options_base = None;
        self.options_error = None;
    }

    pub(crate) fn apply_options_preferences(&mut self, previous: &UiPreferences, next: &UiPreferences) {
        if next.ruler_default != previous.ruler_default {
            self.ruler_open = next.ruler_default;
        }
        self.session.set_autosave(next.autosave);
    }

    pub(crate) fn prepare_backstage_page(&mut self, page: BackstagePage) {
        match page {
            BackstagePage::SaveAs => {
                let already = matches!(&self.action_panel, Some(panel) if panel.kind == PathPanelKind::SaveAs);
                if !already {
                    self.action_panel =
                        Some(PathPanel { overwrite: None, kind: PathPanelKind::SaveAs, text: self.suggested_path(PathPanelKind::SaveAs) });
                }
            }
            BackstagePage::ExportPdf => {
                let already = matches!(&self.action_panel, Some(panel) if panel.kind == PathPanelKind::ExportPdf);
                if !already {
                    self.action_panel =
                        Some(PathPanel { overwrite: None, kind: PathPanelKind::ExportPdf, text: self.suggested_path(PathPanelKind::ExportPdf) });
                }
            }
            _ => self.action_panel = None,
        }
    }

    pub(crate) fn leave_backstage(&mut self) {
        self.backstage = None;
        self.action_panel = None;
    }

    pub(crate) fn save(&mut self) -> Result<PathBuf, EngineError> {
        if self.is_untitled() {
            return Err(EngineError::InvalidDocument("a new document needs a Save As destination".into()));
        }
        match self.session.execute(Command::Save)? {
            CommandResult::Saved(path) => {
                self.after_save(&path);
                self.record_version_snapshot(&path);
                Ok(path)
            }
            other => Err(EngineError::InvalidReply(format!("unexpected save result: {other:?}"))),
        }
    }

    pub(crate) fn save_as(&mut self, path: &Path, confirmed: Option<&Overwrite>) -> Result<PathBuf, EngineError> {
        let saved = self.session.save_as_checked(path, confirmed)?;
        self.invalidate_print_preview();
        self.path = saved.clone();
        self.name = saved.file_name().and_then(|name| name.to_str()).unwrap_or("Untitled").to_owned();
        if self.untitled_seed.as_deref() != Some(saved.as_path())
            && let Some(seed) = self.untitled_seed.take()
        {
            let _ = std::fs::remove_file(seed);
        }
        self.after_save(&saved);
        self.record_version_snapshot(&saved);
        Ok(saved)
    }

    fn after_save(&mut self, _path: &Path) {
        self.last_edit = None;
        self.recovery_draft_present = false;
        self.action_panel = None;
        self.close_dialog = false;
        self.needs_paint = true;
        self.status = Some(i18n::t("Saved").to_owned());
    }

    fn record_version_snapshot(&mut self, path: &Path) {
        let root = self.file_root.clone().unwrap_or_else(|| self.state_area_root().to_path_buf());
        match crate::versions::create_snapshot(&root, path) {
            Ok(crate::versions::SnapshotOutcome::Created { cleanup_warning: Some(detail), .. }) => {
                self.status = Some(i18n::tf("Version snapshot created, but cleanup failed: {detail}", &[("detail", &detail)]));
            }
            Ok(crate::versions::SnapshotOutcome::Created { .. }) => {}
            Ok(crate::versions::SnapshotOutcome::SkippedLarge { .. }) => {
                self.status = Some(i18n::t("Saved; version snapshot skipped: file is larger than the 64 MiB snapshot cap.").to_owned());
            }
            Err(error) => {
                self.status = Some(i18n::tf("Saved; version snapshot failed: {detail}", &[("detail", &error)]));
            }
        }
    }

    pub(crate) fn export_pdf(&mut self, path: &Path, confirmed: Option<&Overwrite>) -> Result<PathBuf, EngineError> {
        let saved = self.session.export_pdf_checked(path, confirmed)?;
        self.action_panel = None;
        self.status = Some(i18n::t("Exported PDF").to_owned());
        Ok(saved)
    }

    /// Writes a recovery draft if the document is dirty; called by the autosave timer.
    pub(crate) fn autosave_if_due(&mut self, now: Instant) -> Result<bool, EngineError> {
        let autosave = self.autosave_enabled();
        self.session.set_autosave(autosave);
        if !autosave {
            return Ok(false);
        }
        let Some(last) = self.last_edit else { return Ok(false) };
        if now.saturating_duration_since(last) < AUTOSAVE_DELAY {
            return Ok(false);
        }
        if self.core_crashed {
            self.last_edit = None;
            return Ok(false);
        }
        match self.session.autosave() {
            Ok(saved) => {
                self.last_edit = None;
                if saved {
                    self.recovery_draft_present = true;
                }
                Ok(saved)
            }
            Err(error) => {
                self.last_edit = Some(Instant::now());
                Err(error)
            }
        }
    }

    pub(crate) fn discard_draft(&mut self) -> Result<(), EngineError> {
        let result = self.session.discard_draft();
        if result.is_ok() {
            self.recovery_draft_present = false;
            self.status = Some(i18n::t("Recovery draft discarded").to_owned());
        }
        result
    }

    /// Maps engine errors to clear UI notices and records core crashes in the breaker.
    pub(crate) fn handle_error(&mut self, error: EngineError) -> Notice {
        let notice = match &error {
            EngineError::SourceChanged => {
                let autosave = self.autosave_enabled();
                self.session.set_autosave(autosave);
                if autosave {
                    match self.session.autosave() {
                        Ok(true) => self.recovery_draft_present = true,
                        Err(EngineError::Core(_) | EngineError::Protocol(_) | EngineError::InvalidReply(_)) => {
                            self.core_crashed = true;
                            let _ = self.session.record_core_crash();
                        }
                        Ok(false) | Err(_) => {}
                    }
                }
                let body = if autosave {
                    i18n::t(
                        "The file on disk changed after it was opened, or the destination changed before writing. Overwriting is blocked to protect external changes. Use Save As to keep your work in a new file; your recovery draft is kept.",
                    )
                } else {
                    i18n::t(
                        "The file on disk changed after it was opened, or the destination changed before writing. Overwriting is blocked to protect external changes. Use Save As to keep your work in a new file; local AutoSave is off, so no recovery draft was written.",
                    )
                };
                Notice { title: i18n::t("Source file changed").to_owned(), body: body.to_owned() }
            }
            EngineError::Core(_) | EngineError::Protocol(_) | EngineError::InvalidReply(_) => {
                self.invalidate_print_preview();
                self.clear_text_selection();
                self.has_graphic_selection = false;
                let allowed = self.session.record_core_crash();
                if allowed {
                    match self.session.restart_core() {
                        Ok(recovered) => {
                            self.core_crashed = false;
                            self.last_edit = None;
                            self.recovery_draft_present = self.session.recovery_draft_exists();
                            if let Err(error) = self.refresh_geometry() {
                                self.core_crashed = true;
                                Notice {
                                    title: i18n::t("Document core stopped").to_owned(),
                                    body: i18n::tf(
                                        "The document core could not be restarted: {detail}. Close the window and reopen the document; your recovery draft is kept when possible.",
                                        &[("detail", &error.to_string())],
                                    ),
                                }
                            } else if recovered {
                                Notice {
                                    title: i18n::t("Document core restarted").to_owned(),
                                    body: i18n::t(
                                        "The document core was restarted and the recovery draft was loaded. Save to keep the recovered changes.",
                                    )
                                    .to_owned(),
                                }
                            } else {
                                Notice {
                                    title: i18n::t("Document core restarted").to_owned(),
                                    body: i18n::t(
                                        "The document core was restarted from the last saved copy. Unsaved edits not yet written to a recovery draft could not be kept.",
                                    )
                                    .to_owned(),
                                }
                            }
                        }
                        Err(error) => {
                            self.core_crashed = true;
                            Notice {
                                title: i18n::t("Document core stopped").to_owned(),
                                body: i18n::tf(
                                    "The document core could not be restarted: {detail}. Close the window and reopen the document; your recovery draft is kept when possible.",
                                    &[("detail", &error.to_string())],
                                ),
                            }
                        }
                    }
                } else {
                    self.core_crashed = true;
                    Notice {
                        title: i18n::t("Document core stopped repeatedly").to_owned(),
                        body: i18n::t(
                            "Automatic reopen is paused after repeated core stops. Close the window and reopen the document after checking the recovery draft.",
                        )
                        .to_owned(),
                    }
                }
            }
            EngineError::Bridge { code, .. } if code == "selection_collapse_unconfirmed" => Notice {
                title: i18n::t("Text insertion paused").to_owned(),
                body: i18n::t("The document did not confirm the cursor movement. No text was inserted. Click where you want to type or select text again, then retry.").to_owned(),
            },
            EngineError::Recovery(_) => Notice {
                title: i18n::t("Recovery draft warning").to_owned(),
                body: i18n::tf("The recovery draft could not be written: {detail}", &[("detail", &error.to_string())]),
            },
            _ => Notice {
                title: i18n::t("Document operation failed").to_owned(),
                body: i18n::tf("The operation failed: {detail}", &[("detail", &error.to_string())]),
            },
        };
        self.status = Some(notice.title.clone());
        self.dialog = Some(notice.clone());
        notice
    }

    pub(crate) fn close(&mut self) {
        let _ = self.session.execute(Command::Close);
        if let Some(seed) = self.untitled_seed.take() {
            let _ = std::fs::remove_file(seed);
        }
        if let Some(preview) = self.print_preview.take() {
            preview.cleanup();
        }
    }

    pub(crate) fn mark_untitled(&mut self, seed: PathBuf, serial: u64) {
        self.untitled_seed = Some(seed);
        self.name = format!("Untitled-{serial}");
        self.status = Some(i18n::t("New blank document").to_owned());
    }

    pub(crate) fn is_untitled(&self) -> bool {
        self.untitled_seed.is_some()
    }

    pub(crate) fn toggle_styles_pane(&mut self) {
        self.styles_open = !self.styles_open;
    }

    pub(crate) fn toggle_navigation_pane(&mut self) -> Result<(), EngineError> {
        self.nav_open = !self.nav_open;
        if self.nav_open && !self.nav_show_pages && !self.nav_loaded {
            self.refresh_navigation_outline()?;
        }
        Ok(())
    }

    /// Builds a bounded outline from the document text (SelectAll + State ≤256 KiB, then
    /// collapse/restore caret). LOK exposes no heading-jump callback here, so this is a truthful
    /// read-only text outline rather than fake navigation.
    pub(crate) fn refresh_navigation_outline(&mut self) -> Result<(), EngineError> {
        let (text, truncated) = self.read_bounded_document_text()?;
        let extraction = outline_lines_from_text(&text);
        self.nav_outline = extraction.lines;
        self.nav_truncated = truncated;
        self.nav_lines_truncated = extraction.truncated_lines;
        self.nav_chars_truncated = extraction.truncated_chars;
        self.nav_loaded = true;
        self.needs_paint = true;
        Ok(())
    }

    /// Inserts a real LOK page break at the caret and marks the document dirty.
    pub(crate) fn insert_page_break(&mut self) -> Result<(), EngineError> {
        self.send_command(".uno:InsertPagebreak", None)
    }

    fn invalidate_print_preview(&mut self) {
        if let Some(preview) = &mut self.print_preview {
            preview.stale = true;
        }
    }

    /// Generate a new, app-owned temporary PDF at a unique managed state path.
    /// Never accept an arbitrary caller path as a preview/cleanup destination.
    /// The existing engine checked-export path is no-clobber and validates PDF
    /// bytes before publication. Keep any old preview unchanged on failure.
    pub(crate) fn generate_print_preview(&mut self) -> Result<PathBuf, EngineError> {
        let now = SystemTime::now();
        let nanos = now.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
        let path = self.state_area_root().join(format!("print-preview-{}-{nanos}.pdf", self.session_id));
        let exported = self.export_pdf(&path, None)?;
        let identity =
            PrintPreviewIdentity::read(&exported).ok_or_else(|| EngineError::UnsafePath("generated PDF preview is not a regular file".into()))?;
        let file = PrintPreviewFile { path: exported.clone(), generated_at: SystemTime::now(), stale: false, identity };
        if let Some(previous) = self.print_preview.replace(file) {
            previous.cleanup();
        }
        self.status = Some(i18n::t("Print preview PDF generated").to_owned());
        Ok(exported)
    }

    /// Suggests a destination for Save As / Export PDF in the document's folder.
    pub(crate) fn suggested_path(&self, kind: PathPanelKind) -> String {
        if self.is_untitled() {
            let fallback = self.path.parent().unwrap_or_else(|| Path::new(""));
            let parent = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| fallback.to_path_buf());
            let filename = match kind {
                PathPanelKind::SaveAs => format!("{}.odt", self.name),
                PathPanelKind::ExportPdf => format!("{}.pdf", self.name),
            };
            return parent.join(filename).to_string_lossy().into_owned();
        }
        let parent = self.path.parent().unwrap_or_else(|| Path::new(""));
        let stem = self.path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("document");
        let filename = match kind {
            PathPanelKind::SaveAs => {
                let ext = self.path.extension().and_then(|ext| ext.to_str()).unwrap_or("odt");
                format!("{stem}-copy.{ext}")
            }
            PathPanelKind::ExportPdf => format!("{stem}.pdf"),
        };
        parent.join(filename).to_string_lossy().into_owned()
    }
}

pub(crate) fn bool_args(property: &str, value: bool) -> String {
    format!("{{\"{property}\":{{\"type\":\"boolean\",\"value\":\"{value}\"}}}}")
}

pub(crate) fn string_args(property: &str, value: &str) -> String {
    format!("{{\"{property}\":{{\"type\":\"string\",\"value\":\"{value}\"}}}}")
}

pub(crate) fn long_args(property: &str, value: i64) -> String {
    format!("{{\"{property}\":{{\"type\":\"long\",\"value\":\"{value}\"}}}}")
}

pub(crate) fn style_apply_args(style: &str, family: &str) -> String {
    format!("{{\"Style\":{{\"type\":\"string\",\"value\":\"{style}\"}},\"FamilyName\":{{\"type\":\"string\",\"value\":\"{family}\"}}}}")
}

pub(crate) fn table_args(columns: u32, rows: u32) -> String {
    format!("{{\"Columns\":{{\"type\":\"long\",\"value\":\"{columns}\"}},\"Rows\":{{\"type\":\"long\",\"value\":\"{rows}\"}}}}")
}

pub(crate) fn paper_format_args(format: u32) -> String {
    format!("{{\"PaperFormat\":{{\"type\":\"long\",\"value\":\"{format}\"}}}}")
}

fn expect_accepted(reply: BridgeReply) -> Result<Vec<BridgeEvent>, EngineError> {
    if matches!(reply.response, BridgeResponse::Accepted { .. }) {
        Ok(reply.events)
    } else {
        Err(EngineError::InvalidReply(format!("unexpected bridge reply: {:?}", reply.response)))
    }
}

fn is_mutating_command(command: &str) -> bool {
    matches!(
        command,
        ".uno:Undo"
            | ".uno:Redo"
            | ".uno:Cut"
            | ".uno:Bold"
            | ".uno:Italic"
            | ".uno:Underline"
            | ".uno:Strikeout"
            | ".uno:CharFontName"
            | ".uno:FontColor"
            | ".uno:CharBackColor"
            | ".uno:Grow"
            | ".uno:Shrink"
            | ".uno:LeftPara"
            | ".uno:CenterPara"
            | ".uno:RightPara"
            | ".uno:JustifyPara"
            | ".uno:DefaultBullet"
            | ".uno:SpacePara1"
            | ".uno:SpacePara115"
            | ".uno:SpacePara15"
            | ".uno:SpacePara2"
            | ".uno:StyleApply"
            | ".uno:InsertPagebreak"
            | ".uno:IncrementIndent"
            | ".uno:DecrementIndent"
            | ".uno:HangingIndent"
            | ".uno:ParaspaceIncrease"
            | ".uno:ParaspaceDecrease"
            | ".uno:SubScript"
            | ".uno:SuperScript"
            | ".uno:ResetAttributes"
            | ".uno:InsertTable"
            | ".uno:InsertGraphic"
            | ".uno:AttributePageSize"
    )
}

/// Converts BGRA (`LOK_TILEMODE_BGRA = 1`) or RGBA (`LOK_TILEMODE_RGBA = 0`) tile pixels to RGBA.
pub(crate) fn tile_rgba(tile: &TileData, expected_width: u32, expected_height: u32) -> Result<Vec<u8>, EngineError> {
    let expected = usize::try_from(expected_width)
        .ok()
        .and_then(|w| usize::try_from(expected_height).ok().and_then(|h| w.checked_mul(h)))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| EngineError::InvalidReply("tile dimensions overflow".into()))?;
    if tile.width != expected_width || tile.height != expected_height || tile.pixels.len() != expected {
        return Err(EngineError::InvalidReply("tile pixel length does not match dimensions".into()));
    }
    match tile.tile_mode {
        0 => Ok(tile.pixels.clone()),
        1 => {
            let mut pixels = tile.pixels.clone();
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            Ok(pixels)
        }
        other => Err(EngineError::InvalidReply(format!("unsupported tile pixel mode {other}"))),
    }
}

fn pixels_for_twips(twips: i64) -> Result<u32, EngineError> {
    if twips <= 0 {
        return Ok(1);
    }
    let twips = u64::try_from(twips).map_err(|_| EngineError::InvalidReply("document size out of range".into()))?;
    let pixels = twips.div_ceil(TWIPS_PER_PIXEL as u64);
    u32::try_from(pixels).map_err(|_| EngineError::InvalidReply("document size out of range".into()))
}

/// Window title with an unsaved-changes marker.
pub(crate) fn window_title(name: &str, dirty: bool) -> String {
    if dirty { format!("{name} * — PHO Docs") } else { format!("{name} — PHO Docs") }
}

/// Splits text on UTF-8 character boundaries into chunks of at most `max_bytes` bytes.
fn utf8_chunks(text: &str, max_bytes: usize) -> Vec<&str> {
    if text.len() <= max_bytes {
        return vec![text];
    }
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let mut end = (start + max_bytes).min(text.len());
        while end > start && !text.is_char_boundary(end) {
            end -= 1;
        }
        if end == start {
            end = text[start..].chars().next().map_or(text.len(), |ch| start + ch.len_utf8());
        }
        chunks.push(&text[start..end]);
        start = end;
    }
    chunks
}

/// Maps egui keys that must be sent as VCL/LibreOffice key codes (not as text input).
/// Values follow `com.sun.star.awt.Key` (letters start at 0x200; special keys at 0x400).
pub(crate) fn lok_key_code(key: egui::Key) -> Option<u32> {
    Some(match key {
        egui::Key::Backspace => 0x0503,
        egui::Key::Tab => 0x0502,
        egui::Key::Enter => 0x0500,
        egui::Key::Escape => 0x0501,
        egui::Key::Delete => 0x0506,
        egui::Key::ArrowLeft => 0x0402,
        egui::Key::ArrowRight => 0x0403,
        egui::Key::ArrowUp => 0x0401,
        egui::Key::ArrowDown => 0x0400,
        egui::Key::Home => 0x0404,
        egui::Key::End => 0x0405,
        egui::Key::PageUp => 0x0406,
        egui::Key::PageDown => 0x0407,
        _ => return None,
    })
}

/// Key edits mark the document dirty on key input.
pub(crate) fn key_edits(key: egui::Key) -> bool {
    matches!(key, egui::Key::Backspace | egui::Key::Delete | egui::Key::Enter | egui::Key::Tab)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tile(mode: i32, pixels: Vec<u8>) -> TileData {
        TileData { width: 1, height: 2, tile_mode: mode, pixels }
    }

    #[test]
    fn dark_page_recolor_inverts_paper_and_keeps_alpha() {
        let page = crate::theme::Tokens::from_theme(crate::theme::ThemeChoice::Black, false, true).page;
        let pixels = [255u8, 255, 255, 200, 0, 0, 0, 64, 128, 64, 32, 255];
        let out = recolor_page_bytes(&pixels, page);
        assert_eq!(&out[0..4], &[page.r(), page.g(), page.b(), 200]);
        assert_eq!(&out[4..8], &[255, 255, 255, 64]);
        assert_eq!(out[11], 255);
        assert_ne!(&out[8..11], &pixels[8..11]);
    }

    #[test]
    fn tile_modes_convert_rgba_and_bgra_to_rgba() {
        let rgba = sample_tile(0, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(tile_rgba(&rgba, 1, 2).unwrap_or_default(), vec![1, 2, 3, 4, 5, 6, 7, 8]);
        let bgra = sample_tile(1, vec![3, 2, 1, 4, 7, 6, 5, 8]);
        assert_eq!(tile_rgba(&bgra, 1, 2).unwrap_or_default(), vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(tile_rgba(&sample_tile(7, vec![0; 8]), 1, 2).is_err());
        assert!(tile_rgba(&sample_tile(0, vec![0; 4]), 1, 2).is_err());
    }

    #[test]
    fn title_and_utf8_chunks_are_bounded() {
        assert_eq!(window_title("report.odt", false), "report.odt — PHO Docs");
        assert_eq!(window_title("report.odt", true), "report.odt * — PHO Docs");
        let text = "xin chào ".repeat(1000);
        let chunks = utf8_chunks(&text, 4000);
        assert!(chunks.iter().all(|chunk| chunk.len() <= 4000));
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn special_keys_map_to_vcl_codes_and_letters_are_text() {
        assert_eq!(lok_key_code(egui::Key::Backspace), Some(0x0503));
        assert_eq!(lok_key_code(egui::Key::Enter), Some(0x0500));
        assert_eq!(lok_key_code(egui::Key::ArrowDown), Some(0x0400));
        assert_eq!(lok_key_code(egui::Key::ArrowUp), Some(0x0401));
        assert_eq!(lok_key_code(egui::Key::Home), Some(0x0404));
        assert_eq!(lok_key_code(egui::Key::End), Some(0x0405));
        assert_eq!(lok_key_code(egui::Key::A), None);
        assert!(key_edits(egui::Key::Backspace));
        assert!(!key_edits(egui::Key::ArrowLeft));
    }
    #[test]
    fn selection_geometry_and_origin_are_bounded_and_truthful() {
        assert_eq!(parse_selection_rectangles("1724, 1724, 1912, 331; 0, 8, 12, 20"), [[1724, 1724, 1912, 331], [0, 8, 12, 20]]);
        assert!(parse_selection_rectangles("EMPTY; -1,2,3,4; 1,2,0,4; 2147483647,1,50,1; 1,2,3; 1,2,3,4,5").is_empty());
        assert_eq!(parse_selection_rectangles(&"1,2,3,4;".repeat(200)).len(), 128);
        let mut origin = MiniSelectionOrigin::default();
        origin.selection_changed(true);
        assert!(origin.anchor.is_none(), "programmatic selection cannot qualify");
        origin.begin((10, 20), true);
        origin.selection_changed(true);
        origin.finish((10, 20));
        assert!(origin.anchor.is_none(), "stale search selection must not be promoted by a click");
        origin.begin((10, 20), true);
        origin.selection_changed(false);
        origin.move_to((90, 20));
        origin.selection_changed(true);
        origin.finish((90, 20));
        assert_eq!(origin.anchor, Some((90, 20)));
        origin.selection_changed(false);
        assert!(origin.anchor.is_none());
    }

    #[test]
    fn clipboard_selection_payloads_reject_empty_or_malformed_geometry() {
        assert!(parse_selection_rectangles("").is_empty());
        assert!(parse_selection_rectangles("  \n ").is_empty());
        assert!(parse_selection_rectangles("EMPTY").is_empty());
        assert!(parse_selection_rectangles("malformed rectangle").is_empty());
        assert!(!parse_selection_rectangles("100, 200, 300, 40").is_empty());
        assert!(!graphic_selection_active(""));
        assert!(!graphic_selection_active(" EMPTY "));
        assert!(graphic_selection_active(r#"4604, 1418, 3599, 1799, 0, {"isWriterGraphic":true}"#));
        assert!(graphic_selection_active("unknown object payload"));
    }

    #[test]
    fn font_size_callback_fixture_parses_point_units_and_clears_mixed_or_invalid() {
        let mut format = FormatState::default();
        assert_eq!(format.font_size, FontSizeState::Unavailable, "no callback is not Default");
        assert_eq!(format.apply_state_payload(".uno:FontHeight=12 pt"), Some(("FontHeight", "12 pt")));
        assert_eq!(format.font_size, FontSizeState::Points(12.0));
        let _ = format.apply_state_payload(".uno:FontHeight=10.5 pt");
        assert_eq!(format.font_size, FontSizeState::Points(10.5));
        let _ = format.apply_state_payload(".uno:CharHeight=11.25");
        assert_eq!(format.font_size, FontSizeState::Points(11.25));
        let _ = format.apply_state_payload(".uno:FontHeight=Default");
        assert_eq!(format.font_size, FontSizeState::Default);
        let _ = format.apply_state_payload(".uno:FontHeight=");
        assert_eq!(format.font_size, FontSizeState::Unavailable, "empty callback is not an explicit default");
        let _ = format.apply_state_payload(".uno:FontHeight=?");
        assert_eq!(format.font_size, FontSizeState::Mixed);
        let _ = format.apply_state_payload(".uno:FontHeight=not-a-size");
        assert_eq!(format.font_size, FontSizeState::Unavailable, "invalid callbacks clear the previous size");
        let _ = format.apply_state_payload(".uno:FontHeight=3 pt");
        assert_eq!(format.font_size, FontSizeState::Points(3.0));
        let _ = format.apply_state_payload(".uno:FontHeight=600 pt");
        assert_eq!(format.font_size, FontSizeState::Points(600.0));
        for invalid in ["not-a-size", "NaN", "inf", "-1", "0"] {
            assert_eq!(FormatState::parse_font_size(invalid), FontSizeState::Unavailable, "invalid size {invalid}");
        }
        assert_eq!(format.font_size, FontSizeState::Points(600.0));
    }

    #[test]
    fn format_state_and_word_count_payload_parsing() {
        let mut format = FormatState::default();
        assert_eq!(format.apply_state_payload(".uno:Bold=true"), Some(("Bold", "true")));
        assert!(format.bold);
        let _ = format.apply_state_payload(".uno:Italic=false");
        assert!(!format.italic);
        let _ = format.apply_state_payload(".uno:CenterPara=true");
        assert_eq!(format.alignment, Alignment::Center);
        let _ = format.apply_state_payload(".uno:CharFontName=Noto Sans Math");
        assert_eq!(format.font_name, "Noto Sans Math");
        let _ = format.apply_state_payload(".uno:FontColor=16711680");
        assert_eq!(format.text_color, "Red");
        let _ = format.apply_state_payload(".uno:CharBackColor=16776960");
        assert_eq!(format.highlight, "Yellow");
        let _ = format.apply_state_payload(".uno:FontColor=123456");
        let _ = format.apply_state_payload(".uno:CharBackColor=?");
        assert_eq!(format.text_color, "Unavailable");
        assert_eq!(format.highlight, "Unavailable");
        let _ = format.apply_state_payload(".uno:CharBackColor=-1");
        assert_eq!(format.highlight, "None");
        let _ = format.apply_state_payload(".uno:SpacePara15=true");
        assert_eq!(format.line_spacing, LineSpacing::OneAndHalf);
        let _ = format.apply_state_payload(".uno:StyleApply=Heading 2");
        assert_eq!(format.style, ParagraphStyle::Heading2);
        let _ = format.apply_state_payload(".uno:StyleApply=Numbering 123");
        assert!(format.numbering);
        let _ = format.apply_state_payload(".uno:DefaultBullet=true");
        assert!(format.bullet);
        assert_eq!(parse_numbers("17 words, 114 characters"), vec![17, 114]);
        assert_eq!(
            string_args("CharFontName.FamilyName", "STIXGeneral"),
            "{\"CharFontName.FamilyName\":{\"type\":\"string\",\"value\":\"STIXGeneral\"}}"
        );
        assert_eq!(long_args("FontColor", 255), "{\"FontColor\":{\"type\":\"long\",\"value\":\"255\"}}");
        assert_eq!(long_args("CharBackColor", -1), "{\"CharBackColor\":{\"type\":\"long\",\"value\":\"-1\"}}");
        assert_eq!(
            style_apply_args("Title", "ParagraphStyles"),
            "{\"Style\":{\"type\":\"string\",\"value\":\"Title\"},\"FamilyName\":{\"type\":\"string\",\"value\":\"ParagraphStyles\"}}"
        );
    }
    #[test]
    fn all_formatting_commands_mark_mutation() {
        for command in [
            ".uno:Strikeout",
            ".uno:CharFontName",
            ".uno:FontColor",
            ".uno:CharBackColor",
            ".uno:Grow",
            ".uno:Shrink",
            ".uno:LeftPara",
            ".uno:CenterPara",
            ".uno:JustifyPara",
            ".uno:DefaultBullet",
            ".uno:SpacePara1",
            ".uno:SpacePara15",
            ".uno:StyleApply",
            ".uno:RightPara",
            ".uno:SpacePara115",
            ".uno:SpacePara2",
            ".uno:IncrementIndent",
            ".uno:DecrementIndent",
            ".uno:HangingIndent",
            ".uno:ParaspaceIncrease",
            ".uno:ParaspaceDecrease",
            ".uno:SubScript",
            ".uno:SuperScript",
            ".uno:ResetAttributes",
            ".uno:InsertTable",
            ".uno:InsertGraphic",
            ".uno:AttributePageSize",
        ] {
            assert!(is_mutating_command(command), "{command}");
        }
        assert!(!is_mutating_command(".uno:Copy"));
        assert!(!is_mutating_command(".uno:SelectAll"));
        assert!(!is_mutating_command(".uno:ControlCodes"));
    }
    #[test]
    fn p4b1_helpers_and_new_state_callbacks() {
        assert_eq!(table_args(3, 2), "{\"Columns\":{\"type\":\"long\",\"value\":\"3\"},\"Rows\":{\"type\":\"long\",\"value\":\"2\"}}");
        assert_eq!(paper_format_args(4), "{\"PaperFormat\":{\"type\":\"long\",\"value\":\"4\"}}");
        assert_eq!(PageSize::A4.code(), 4);
        assert_eq!(PageSize::Letter.code(), 8);
        let mut format = FormatState::default();
        assert!(format.apply_state_payload(".uno:SubScript=true").is_some());
        assert!(format.subscript && !format.superscript);
        assert!(format.apply_state_payload(".uno:SuperScript=true").is_some());
        assert!(format.superscript && !format.subscript);
        assert!(format.apply_state_payload(".uno:ControlCodes=true").is_some());
        assert!(format.control_codes);
        assert!(format.apply_state_payload(".uno:RightPara=true").is_some());
        assert_eq!(format.alignment, Alignment::Right);
        assert!(format.apply_state_payload(".uno:SpacePara2=true").is_some());
        assert_eq!(format.line_spacing, LineSpacing::Double);
        assert!(format.apply_state_payload(".uno:SpacePara115=true").is_some());
        assert_eq!(format.line_spacing, LineSpacing::OneAndFifteen);
        assert_eq!(LineSpacing::ALL.len(), 4);
        let metrics = RulerMetrics::parse("{ \"margin1\": 1440, \"margin2\": 720, \"pageWidth\": 12240 }").unwrap_or_else(|| panic!("ruler metrics"));
        assert_eq!(metrics.margin1, 1440.0);
        assert_eq!(metrics.margin2, 720.0);
        assert!(RulerMetrics::parse("{ \"margin1\": 0, \"margin2\": 0, \"pageWidth\": 0 }").is_none());
        assert!(RulerMetrics::parse("not-json").is_none());
    }
    #[test]
    fn outline_lines_are_trimmed_bounded_and_truncated() {
        let plain = outline_lines_from_text("  first \n\n second  ");
        assert_eq!(plain.lines, vec!["first", "second"]);
        assert!(!plain.truncated_lines && !plain.truncated_chars);
        let long = "a".repeat(200);
        let long_extract = outline_lines_from_text(&long);
        let short = &long_extract.lines[0];
        assert_eq!(short.chars().count(), 80);
        assert!(short.ends_with('…'));
        assert!(long_extract.truncated_chars);
        assert!(!long_extract.truncated_lines);
        let many: String = (0..150).map(|i| format!("line {i}\n")).collect();
        let many_extract = outline_lines_from_text(&many);
        assert_eq!(many_extract.lines.len(), 100);
        assert!(many_extract.truncated_lines, "line cap truncation must be reported");
        let exactly: String = (0..100).map(|i| format!("line {i}\n")).collect();
        assert!(!outline_lines_from_text(&exactly).truncated_lines);
    }
    #[test]
    fn fallback_lines_navigation_and_key_modifier_bits() {
        assert_eq!(fallback_lines_from_text(""), Vec::<String>::new());
        assert_eq!(fallback_lines_from_text("xin chào\nsecond"), vec!["xin chào", "second"]);
        assert_eq!(pho_docs_protocol::KEY_MODIFIER_SHIFT, 1);
        assert_eq!(pho_docs_protocol::KEY_MODIFIER_CTRL, 2);
        assert_eq!(pho_docs_protocol::KEY_MODIFIER_ALT, 4);
        let request = BridgeRequest::Key { event: KeyEventKind::KeyInput, char_code: 0, key_code: 0x0405, modifiers: 1 };
        let frame = pho_docs_protocol::Frame::json(&request).unwrap_or_else(|error| panic!("encode: {error}"));
        let decoded: BridgeRequest = frame.decode_json().unwrap_or_else(|error| panic!("decode: {error}"));
        assert_eq!(decoded, request);
    }
    #[test]
    fn find_args_and_value_validation() {
        assert!(find_value_valid("xin chào", false));
        assert!(find_value_valid("", true));
        assert!(!find_value_valid("", false));
        assert!(!find_value_valid("bad\"quote", false));
        assert!(!find_value_valid("bad\\slash", false));
        assert!(!find_value_valid("line\nbreak", false));
        assert!(selection_matches("xin chào", "XIN CHÀO"));
        assert!(!selection_matches("the cat sat", "cat"));
        assert_eq!(
            search_args("Hello", true),
            "{\"SearchItem.SearchString\":{\"type\":\"string\",\"value\":\"Hello\"},\"SearchItem.Backward\":{\"type\":\"boolean\",\"value\":\"true\"}}"
        );
        assert_eq!(
            replace_args("xin chào", "tạm biệt", false, 3),
            "{\"SearchItem.SearchString\":{\"type\":\"string\",\"value\":\"xin chào\"},\"SearchItem.Backward\":{\"type\":\"boolean\",\"value\":\"false\"},\"SearchItem.ReplaceString\":{\"type\":\"string\",\"value\":\"tạm biệt\"},\"SearchItem.Command\":{\"type\":\"long\",\"value\":\"3\"}}"
        );
    }
}
