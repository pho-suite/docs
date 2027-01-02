//! Per-document window state: engine session, tile grid, input/commands and notices.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use egui::{Color32, ColorImage, TextureHandle, TextureId, TextureOptions};
use pho_docs_engine::{
    Baseline, BridgeReply, Command, CommandResult, EngineConfig, EngineError, NativeViewMode, Overwrite, OwnedPrintPreview, OwnedUntitledSeed,
    Session, TileData,
};
use pho_docs_protocol::{
    BridgeEvent, BridgeRequest, BridgeResponse, ExtTextInputKind, KeyEventKind, MAX_EXT_TEXT_BYTES, MAX_SELECTION_BYTES, MouseEventKind,
    PageGeometry, PageRect, WriterGraphicSelection, parse_writer_graphic_selection,
};

use crate::commands::SelectionContext;
use crate::i18n;
use crate::state::{OptionsPage, UiPreferences};

/// LibreOffice tile coordinates use 15 twips per 96-dpi pixel.
pub(crate) const TWIPS_PER_PIXEL: i64 = 15;
/// Largest tile requested from the bridge (the protocol also caps each tile at 1024x1024).
const TILE_PIXELS: u32 = 1024;
/// Bound the number of resident tiles per document (48 MiB of RGBA).
const MAX_TILES: usize = 12;
const MAX_PAINT_INVALIDATIONS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TileRegion {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl TileRegion {
    fn initial() -> Self {
        Self { x0: 0, y0: 0, x1: TILE_PIXELS, y1: 2 * TILE_PIXELS }
    }

    /// Half-open document-pixel interval of the visible page, not the whole scroll content.
    pub(crate) fn from_viewport(page: egui::Rect, clip: egui::Rect, zoom: f32) -> Self {
        let visible = page.intersect(clip);
        if !zoom.is_finite() || zoom <= 0.0 || !visible.is_positive() || !visible.is_finite() || !page.is_finite() {
            return Self { x0: 0, y0: 0, x1: 0, y1: 0 };
        }
        let min = (visible.min - page.min) / zoom;
        let max = (visible.max - page.min) / zoom;
        Self { x0: min.x.floor() as u32, y0: min.y.floor() as u32, x1: max.x.ceil() as u32, y1: max.y.ceil() as u32 }
    }

    fn keys(self, width: u32, height: u32) -> (Vec<(u32, u32, u32, u32)>, bool) {
        let (x0, y0, x1, y1) = (self.x0.min(width), self.y0.min(height), self.x1.min(width), self.y1.min(height));
        if x0 >= x1 || y0 >= y1 {
            return (Vec::new(), false);
        }
        let mut keys = Vec::new();
        for row in y0 / TILE_PIXELS..y1.div_ceil(TILE_PIXELS) {
            for col in x0 / TILE_PIXELS..x1.div_ceil(TILE_PIXELS) {
                if keys.len() == MAX_TILES {
                    return (keys, true);
                }
                let (x, y) = (col * TILE_PIXELS, row * TILE_PIXELS);
                keys.push((x, y, (width - x).min(TILE_PIXELS), (height - y).min(TILE_PIXELS)));
            }
        }
        (keys, false)
    }
}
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

/// Local view-only draft. A fit choice is tied to the actual geometry
/// revision at selection; a replacement layout requires a fresh choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ZoomDraft {
    pub(crate) percent: String,
    pub(crate) fit: Option<ZoomPreset>,
    pub(crate) fit_revision: Option<u64>,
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

/// The clipboard's visual availability, not authority to perform an edit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ClipboardSelectionVisual {
    #[default]
    Unknown,
    None,
    Text,
    Graphic,
}

fn text_selection_geometry(payload: &str) -> (ClipboardSelectionVisual, Vec<[i32; 4]>) {
    let payload = payload.trim();
    if payload.is_empty() || payload.eq_ignore_ascii_case("EMPTY") {
        return (ClipboardSelectionVisual::None, Vec::new());
    }
    // LOK's documented semicolon-separated selection rectangles. Keep only
    // bounded positive geometry, preserving clipboard visual classification.
    let rectangles: Vec<_> = payload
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
        .collect();
    let visual = if rectangles.is_empty() { ClipboardSelectionVisual::Unknown } else { ClipboardSelectionVisual::Text };
    (visual, rectangles)
}

#[cfg(test)]
fn text_selection_visual(payload: &str) -> ClipboardSelectionVisual {
    text_selection_geometry(payload).0
}

fn graphic_selection_active(payload: &str) -> bool {
    let payload = payload.trim();
    !payload.is_empty() && !payload.eq_ignore_ascii_case("EMPTY")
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

/// A confirmed directory publication can still have independent cache/baseline
/// and recovery ownership warnings. The production projection reads the actual
/// Session flags; these typed values avoid depending on concurrent fault timing
/// in the rendered UI tests.
#[derive(Clone, Copy)]
pub(crate) struct ConfirmedSaveAuthority {
    pub(crate) baseline_verified: bool,
    pub(crate) recovery_ownership_verified: bool,
    pub(crate) source_cache_current: bool,
}

/// Immutable view of the current session's save/recovery authorities. Never
/// infer these from the transient status message or the dirty flag.
#[derive(Clone, Copy)]
pub(crate) struct SaveAuthorityStatus {
    pub(crate) publication_unconfirmed: bool,
    pub(crate) ordered_command_uncertain: bool,
    pub(crate) text_input_uncertain: bool,
    pub(crate) confirmed: ConfirmedSaveAuthority,
}

impl SaveAuthorityStatus {
    fn warnings(self) -> [Option<&'static str>; 6] {
        [
            self.publication_unconfirmed.then(|| i18n::t("Save publication uncertain")),
            self.ordered_command_uncertain.then(|| i18n::t("Command completion uncertain")),
            (!self.confirmed.baseline_verified).then(|| i18n::t("Destination verification unavailable")),
            (!self.confirmed.recovery_ownership_verified).then(|| i18n::t("Destination recovery ownership unavailable")),
            (!self.confirmed.source_cache_current).then(|| i18n::t("Recovery cache unavailable")),
            self.text_input_uncertain.then(|| i18n::t("Text input completion uncertain")),
        ]
    }

    pub(crate) fn has_warning(self) -> bool {
        self.publication_unconfirmed
            || self.ordered_command_uncertain
            || self.text_input_uncertain
            || !self.confirmed.baseline_verified
            || !self.confirmed.recovery_ownership_verified
            || !self.confirmed.source_cache_current
    }

    pub(crate) fn warning_detail(self) -> Option<String> {
        if !self.has_warning() {
            return None;
        }
        let mut detail = self.warnings().into_iter().flatten().collect::<Vec<_>>().join(" • ");
        detail.push_str(". ");
        detail.push_str(i18n::t("Check any previous recovery drafts before closing or reopening the document."));
        Some(detail)
    }

    pub(crate) fn can_snapshot(self, untitled: bool, dirty: bool) -> bool {
        !self.has_warning() && !untitled && !dirty
    }
}

/// Last accepted point of a real canvas-origin primary mouse generation.
/// Stored separately from UI hover/focus so a hidden surface cannot invent
/// a Move or release, and an actual engine down is matched exactly once.
#[derive(Clone, Copy)]
struct CanvasPrimaryPoint {
    x: i32,
    y: i32,
    modifiers: i32,
}

/// A primary gesture starts on a positively selected Writer graphic. An
/// actual accepted changed Move may already have modified the document;
/// retain that possibility through the matching release/cancellation.
#[derive(Clone, Copy)]
struct GraphicPrimaryDrag {
    object: u64,
    start: (i32, i32),
    eligible: bool,
    moved: bool,
}

/// UI-only mini-toolbar provenance, never clipboard or editing authority.
/// LOK callback batches are untagged: these are bounded presentation receipts,
/// not proof of native causality (an overlapping stale selection is possible).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MiniSelectionDelivery {
    Primary,
    NextPaint,
    Unrelated,
}

#[derive(Default)]
struct MiniSelectionOrigin {
    gesture: Option<MiniSelectionGesture>,
    anchor: Option<(i32, i32)>,
    passive_fenced: bool,
}

struct MiniSelectionGesture {
    start: (i32, i32),
    last: (i32, i32),
    displaced: bool,
    moved: bool,
    saw_clear: bool,
    primary_fresh: bool,
    passive_fresh: bool,
    primary_empty: bool,
    next_paint: bool,
}

impl MiniSelectionOrigin {
    fn clear(&mut self) {
        self.gesture = None;
        self.anchor = None;
    }

    fn fence(&mut self) {
        self.passive_fenced = true;
        self.clear();
    }

    fn fence_passive(&mut self) {
        self.passive_fenced = true;
        if let Some(gesture) = &mut self.gesture {
            gesture.next_paint = false;
            gesture.passive_fresh = false;
        }
    }

    fn interrupt(&mut self) {
        if self.gesture.is_some() {
            self.fence();
        } else {
            self.clear();
        }
    }

    fn begin(&mut self, start: (i32, i32), visual: ClipboardSelectionVisual) {
        self.interrupt();
        self.gesture = Some(MiniSelectionGesture {
            start,
            last: start,
            displaced: false,
            moved: false,
            saw_clear: visual == ClipboardSelectionVisual::None,
            primary_fresh: false,
            passive_fresh: false,
            primary_empty: false,
            next_paint: false,
        });
    }

    fn revoke_next_paint(&mut self) {
        if let Some(gesture) = &mut self.gesture {
            gesture.next_paint = false;
        }
    }

    // Called only after an actual accepted Move of a currently held primary
    // generation. Repeated same-coordinate catch-up moves grant nothing.
    fn move_to(&mut self, point: (i32, i32)) {
        if let Some(gesture) = &mut self.gesture {
            let changed = gesture.last != point;
            gesture.displaced |= changed;
            if changed {
                // Passive evidence belongs only to the latest accepted
                // distinct position. A later empty paint cannot renew it.
                gesture.passive_fresh = false;
            }
            gesture.last = point;
            let beyond_start = gesture.start.0.abs_diff(point.0) > 30 || gesture.start.1.abs_diff(point.1) > 30;
            gesture.moved |= beyond_start;
            gesture.next_paint = changed && beyond_start && gesture.saw_clear && !self.passive_fenced;
        }
    }

    // Consume before sending the very next actual PaintTile request, even
    // when its reply has no selection callback, invalid pixels, or an error.
    fn take_next_paint(&mut self, held: bool) -> bool {
        self.gesture.as_mut().is_some_and(|gesture| std::mem::take(&mut gesture.next_paint) && held && !self.passive_fenced)
    }

    fn observe(&mut self, visual: ClipboardSelectionVisual, changed: bool, delivery: MiniSelectionDelivery, genuine_empty: bool) {
        use MiniSelectionDelivery::{NextPaint, Primary, Unrelated};
        if visual != ClipboardSelectionVisual::Text || changed {
            self.anchor = None;
        }
        if let Some(gesture) = &mut self.gesture {
            match (delivery, visual) {
                (Primary, ClipboardSelectionVisual::None) => {
                    gesture.saw_clear = true;
                    gesture.primary_empty |= genuine_empty;
                    gesture.primary_fresh = false;
                    gesture.passive_fresh = false;
                    gesture.next_paint = false;
                }
                (Primary, ClipboardSelectionVisual::Text) if gesture.saw_clear && gesture.moved && changed => {
                    gesture.primary_fresh = true;
                    gesture.next_paint = false;
                }
                (NextPaint, ClipboardSelectionVisual::Text) if gesture.saw_clear && gesture.moved && changed && !self.passive_fenced => {
                    gesture.passive_fresh = true;
                }
                (_, ClipboardSelectionVisual::Graphic | ClipboardSelectionVisual::Unknown) => self.fence(),
                (Unrelated | NextPaint, _) if changed || visual != ClipboardSelectionVisual::Text => self.fence(),
                _ => {}
            }
        }
    }

    fn finish(&mut self, point: (i32, i32), has_geometry: bool, visual: ClipboardSelectionVisual) {
        self.anchor = None;
        if let Some(gesture) = self.gesture.take() {
            if gesture.displaced || point != gesture.start {
                // A completed displaced drag may still have an untagged
                // delayed receipt. Future passive admission must be rearmed.
                self.passive_fenced = true;
            } else if gesture.primary_empty && visual == ClipboardSelectionVisual::None && !has_geometry {
                // Actual matched caret click, not merely a passive empty
                // callback or an initial/guessed visual state.
                self.passive_fenced = false;
            }
            let fresh = gesture.primary_fresh || (gesture.passive_fresh && point == gesture.last);
            if gesture.moved && fresh && has_geometry {
                self.anchor = Some(point);
            }
        }
    }
}

/// The visual parser intentionally keeps usable fragments for ordinary drawing
/// and clipboard availability. Passive mini evidence is stricter only: every
/// documented semicolon-separated rectangle must be valid, bounded and present.
/// The native bridge caps callback payloads at 4096 bytes; reject that boundary
/// rather than treating potentially truncated geometry as presentation evidence.
fn complete_mini_text_rectangles(payload: &str, rectangles: &[[i32; 4]]) -> bool {
    !rectangles.is_empty() && payload.len() < 4096 && payload.trim().split(';').count() == rectangles.len()
}

/// UI state for the exact PDF publication receipt from the engine.
#[derive(Debug)]
pub(crate) struct PrintPreviewFile {
    receipt: OwnedPrintPreview,
    pub(crate) generated_at: SystemTime,
    pub(crate) stale: bool,
}

impl PrintPreviewFile {
    pub(crate) fn path(&self) -> &Path {
        self.receipt.path()
    }

    pub(crate) fn current_bytes(&self) -> Option<u64> {
        self.receipt.current_bytes()
    }

    pub(crate) fn is_current(&self) -> bool {
        !self.stale && self.receipt.is_current()
    }

    fn cleanup(self) {
        self.receipt.cleanup();
    }
}

/// Ownership of the native fullscreen transition. Borrowed fullscreen must
/// remain untouched when the local Focus view exits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FocusViewport {
    /// This active Focus interval lacks continuous native authority; only an
    /// explicit exit followed by a new entry may attempt native ownership.
    LocalOnly,
    Borrowed,
    Owned {
        acknowledged: bool,
    },
}

/// A document window owns one engine session (one core process, A4) and its tile grid.
pub(crate) struct DocumentWindow {
    pub(crate) session_id: String,
    pub(crate) viewport_id: egui::ViewportId,
    /// Exact host window assigned once by Workspace; never infer from titles.
    pub(crate) workspace_window_id: Option<pho_window::WindowId>,
    pub(crate) name: String,
    path: PathBuf,
    session: Session,
    // Keep the typed publication warning visible until this window is reopened.
    publication_uncertain: bool,
    pub(crate) document_width_px: u32,
    pub(crate) document_height_px: u32,
    pub(crate) tiles: Vec<RenderedTile>,
    tile_region: TileRegion,
    tile_geometry_epoch: u64,
    tile_invalidation_streak: u8,
    /// Exact last reported LOK twips, not the ceil-rounded texture extent.
    document_extent_twips: (i64, i64),
    /// Physical page list is independent of the resident/visible tile region.
    pub(crate) page_geometry: Option<PageGeometry>,
    page_geometry_epoch: u64,
    page_geometry_queried_epoch: Option<u64>,
    // An old bridge may reject the optional request and discard queued callbacks.
    // Never probe it again until an actual new core process is opened.
    page_geometry_unsupported: bool,
    pub(crate) viewport_page_index: usize,
    /// Ordinals of actual physical pages positively intersecting the viewport.
    pub(crate) viewport_visible_pages: Vec<usize>,
    requested_view_page: Option<(u64, usize, PageRect)>,
    pub(crate) zoom_target_page: usize,
    pub(crate) zoom_anchor_requested: bool,
    pub(crate) canvas_scroll_offset: egui::Vec2,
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
    untitled_seed_baseline: Option<Baseline>,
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
    pub(crate) clipboard_selection: ClipboardSelectionVisual,
    pub(crate) selection_rectangles: Vec<[i32; 4]>,
    mini_selection: MiniSelectionOrigin,
    canvas_primary: Option<CanvasPrimaryPoint>,
    writer_graphic: Option<WriterGraphicSelection>,
    graphic_primary: Option<GraphicPrimaryDrag>,
    #[cfg(test)]
    pub(crate) test_graphic_selection_payload: Option<String>,
    pub(crate) zoom_preset: Option<ZoomPreset>,
    pub(crate) zoom_dialog: Option<ZoomDraft>,
    pub(crate) command_search_open: bool,
    pub(crate) command_search_query: String,
    pub(crate) command_search_focus: bool,
    pub(crate) command_search_pointer_capture: bool,
    pub(crate) command_search_key_capture: Vec<egui::Key>,
    // Accepted mapped canvas key downs: Search must not steal their release.
    pub(crate) command_search_canvas_keys: Vec<egui::Key>,
    pub(crate) command_search_epoch: u64,
    pub(crate) sample_preview: Option<PathBuf>,
    pub(crate) insert_panel: Option<InsertPanel>,
    pub(crate) ruler_open: bool,
    pub(crate) vertical_ruler_open: bool,
    pub(crate) ruler_metrics: Option<RulerMetrics>,
    pub(crate) page_size: Option<PageSize>,
    pub(crate) page_orientation: PageOrientation,
    /// A successful explicit orientation command, not the initial extent estimate.
    pub(crate) page_orientation_known: bool,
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

    /// Opens an engine-created New blank seed as an untitled document.
    #[cfg(test)]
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

    pub(crate) fn open_created_seed(
        config: EngineConfig,
        session_id: String,
        seed: &OwnedUntitledSeed,
        serial: u64,
        prefs: Arc<Mutex<UiPreferences>>,
        file_root: Option<PathBuf>,
    ) -> Result<Self, EngineError> {
        let session = Session::open_created_seed(config, session_id.clone(), seed)?;
        let mut document = Self::from_session(session, session_id, prefs, file_root)?;
        document.mark_untitled(seed.path().to_path_buf(), serial);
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
            workspace_window_id: None,
            session_id,
            name,
            path: destination,
            session,
            publication_uncertain: false,
            document_width_px: width_px,
            document_height_px: height_px,
            tiles: Vec::new(),
            tile_region: TileRegion::initial(),
            tile_geometry_epoch: 0,
            tile_invalidation_streak: 0,
            document_extent_twips: (info.width_twips, info.height_twips),
            page_geometry: None,
            page_geometry_epoch: 0,
            page_geometry_queried_epoch: None,
            page_geometry_unsupported: false,
            viewport_page_index: 0,
            viewport_visible_pages: Vec::new(),
            requested_view_page: None,
            zoom_target_page: 0,
            zoom_anchor_requested: false,
            canvas_scroll_offset: egui::Vec2::ZERO,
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
            untitled_seed_baseline: None,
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
            clipboard_selection: ClipboardSelectionVisual::Unknown,
            selection_rectangles: Vec::new(),
            mini_selection: MiniSelectionOrigin::default(),
            canvas_primary: None,
            writer_graphic: None,
            graphic_primary: None,
            #[cfg(test)]
            test_graphic_selection_payload: None,
            zoom_preset: None,
            zoom_dialog: None,
            command_search_open: false,
            command_search_query: String::new(),
            command_search_focus: false,
            command_search_pointer_capture: false,
            command_search_key_capture: Vec::new(),
            command_search_canvas_keys: Vec::new(),
            command_search_epoch: 0,
            sample_preview: None,
            insert_panel: None,
            ruler_open: false,
            vertical_ruler_open: false,
            ruler_metrics: None,
            page_size: None,
            page_orientation: if width_px > height_px { PageOrientation::Landscape } else { PageOrientation::Portrait },
            page_orientation_known: false,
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
        self.save_authority_status().can_snapshot(self.is_untitled(), self.is_dirty())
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
        (self.document_width_px.max(1), self.document_height_px.max(1))
    }

    pub(crate) fn refresh_viewport_tiles(&mut self, region: TileRegion) -> Result<(), EngineError> {
        self.tile_region = region;
        let was_truncated = self.tile_truncated;
        let result = self.refresh_tiles();
        if was_truncated != self.tile_truncated {
            // Status is rendered before the canvas; refresh the warning only
            // when the actual visible-area cap state changes.
            self.repaint_requested = true;
        }
        result
    }

    fn defer_invalidated_tiles(&mut self) -> Result<(), EngineError> {
        self.tiles.clear();
        self.tile_truncated = false;
        self.needs_paint = true;
        self.tile_invalidation_streak = self.tile_invalidation_streak.saturating_add(1);
        if self.tile_invalidation_streak >= MAX_PAINT_INVALIDATIONS {
            // The bridge is still alive; do not turn a volatile paint into session recovery.
            // The existing actionable error notice pauses automatic retry until dismissed.
            self.repaint_requested = false;
            return Err(EngineError::Bridge {
                code: "paint_invalidated".into(),
                message: "Document changed repeatedly during viewport painting; dismiss this notice to retry.".into(),
            });
        }
        self.repaint_requested = true;
        Ok(())
    }

    /// Paint visible tiles only. Pure scroll preserves overlapping textures; edits invalidate them.
    /// The old valid cache is retained until every missing tile is validated. Even staging two
    /// full sets is bounded by 24 tiles of RGBA; only 12 tiles remain resident.
    pub(crate) fn refresh_tiles(&mut self) -> Result<(), EngineError> {
        let geometry = (self.document_width_px, self.document_height_px);
        let epoch = self.tile_geometry_epoch;
        let (keys, truncated) = self.tile_region.keys(geometry.0, geometry.1);
        let dirty = self.needs_paint;
        let key_of = |t: &RenderedTile| (t.x_px, t.y_px, t.width, t.height);
        if !dirty && self.tiles.iter().map(key_of).eq(keys.iter().copied()) {
            self.tile_invalidation_streak = 0;
            self.tile_truncated = truncated;
            return Ok(());
        }
        if dirty {
            // Old content must not be displayed after an edit or recovery if a refresh fails.
            self.tiles.clear();
        }
        self.needs_paint = false;
        let mut missing = Vec::new();
        for &(x_px, y_px, width, height) in &keys {
            if self.tiles.iter().any(|t| key_of(t) == (x_px, y_px, width, height)) {
                continue;
            }
            let result = (|| {
                let x_twips =
                    i32::try_from(i64::from(x_px) * TWIPS_PER_PIXEL).map_err(|_| EngineError::InvalidReply("tile x offset out of range".into()))?;
                let y_twips =
                    i32::try_from(i64::from(y_px) * TWIPS_PER_PIXEL).map_err(|_| EngineError::InvalidReply("tile y offset out of range".into()))?;
                let eligible = self.mini_selection.take_next_paint(self.canvas_primary.is_some());
                let reply = self.session.forward(BridgeRequest::PaintTile { width, height, x_twips, y_twips })?;
                let tile_result = (|| {
                    let tile = reply.tile.ok_or_else(|| EngineError::InvalidReply("tile reply is missing pixels".into()))?;
                    if tile.width != width || tile.height != height {
                        return Err(EngineError::InvalidReply("tile dimensions do not match request".into()));
                    }
                    let pixels = tile_rgba(&tile, width, height)?;
                    Ok(RenderedTile { x_px, y_px, width, height, pixels, texture: None })
                })();
                if tile_result.is_err() {
                    self.mini_selection.fence();
                }
                // Ordinary visual callback effects still apply even on a bad
                // tile; only mini presentation requires a valid tile receipt.
                self.apply_events_from(
                    reply.events,
                    if eligible && tile_result.is_ok() { MiniSelectionDelivery::NextPaint } else { MiniSelectionDelivery::Unrelated },
                );
                tile_result
            })();
            match result {
                Ok(tile) => {
                    // Any paint callback requesting a fresh paint invalidates the transaction,
                    // including the first tile of an initially empty cache. Discard all staging
                    // before requesting any further tile in this generation.
                    if epoch != self.tile_geometry_epoch || self.needs_paint {
                        return self.defer_invalidated_tiles();
                    }
                    missing.push(tile);
                }
                Err(error) => {
                    self.mini_selection.fence();
                    self.needs_paint = dirty || self.needs_paint;
                    if self.needs_paint {
                        self.tiles.clear();
                    }
                    return Err(error);
                }
            }
        }
        if self.page_geometry_queried_epoch != Some(self.page_geometry_epoch) {
            if let Err(error) = self.refresh_page_geometry() {
                self.needs_paint = dirty || self.needs_paint;
                if self.needs_paint {
                    self.tiles.clear();
                }
                return Err(error);
            }
            if epoch != self.tile_geometry_epoch || self.needs_paint {
                // A query can deliver real LOK invalidation callbacks. Never
                // publish staged pixels after invalidation just because paint
                // itself succeeded. The same bounded defer applies.
                return self.defer_invalidated_tiles();
            }
        }
        self.tile_invalidation_streak = 0;
        self.tiles.append(&mut missing);
        self.tiles.retain(|t| keys.contains(&key_of(t)));
        self.tiles.sort_by_key(|t| (t.y_px, t.x_px));
        self.tile_truncated = truncated;
        Ok(())
    }

    fn invalidate_page_geometry(&mut self) {
        if self.page_geometry.is_some() || !self.viewport_visible_pages.is_empty() || self.requested_view_page.is_some() {
            self.repaint_requested = true;
        }
        self.viewport_visible_pages.clear();
        self.requested_view_page = None;
        self.page_geometry = None;
        self.page_geometry_epoch = self.page_geometry_epoch.wrapping_add(1);
        self.page_geometry_queried_epoch = None;
    }

    /// Withdraw geometry before a known layout-changing operation, even if
    /// a later chunk/error prevents its normal dirty-state update.
    fn prepare_layout_edit(&mut self) {
        self.invalidate_page_geometry();
        self.needs_paint = true;
    }

    fn retire_unavailable_page_fit(&mut self) {
        if self.zoom_preset.is_some() {
            self.clear_zoom_preset();
            self.status = Some(i18n::t("Page geometry is unavailable; use manual zoom.").to_owned());
            self.repaint_requested = true;
        }
    }

    fn refresh_page_geometry(&mut self) -> Result<(), EngineError> {
        let generation = self.page_geometry_epoch;
        if self.page_geometry_unsupported {
            self.page_geometry_queried_epoch = Some(generation);
            self.retire_unavailable_page_fit();
            return Ok(());
        }
        self.mini_selection.revoke_next_paint();
        let reply = match self.session.forward(BridgeRequest::PageGeometry) {
            Ok(reply) => reply,
            // Protocol-1 older bridges may not implement the optional read-only
            // query. Cache unsupported capability for this process rather
            // than dropping callback queues on repeated unsupported probes. Other transport/protocol
            // errors keep the existing Session failure path.
            Err(EngineError::Bridge { code, .. }) if code == "unknown_request" || code == "unsupported" => {
                self.mini_selection.interrupt();
                self.page_geometry_unsupported = true;
                self.page_geometry_queried_epoch = Some(generation);
                self.retire_unavailable_page_fit();
                return Ok(());
            }
            Err(error) => {
                self.mini_selection.fence();
                return Err(error);
            }
        };
        self.apply_events(reply.events);
        let BridgeResponse::PageGeometry { geometry } = reply.response else {
            return Err(EngineError::InvalidReply("unexpected page geometry reply".into()));
        };
        if generation != self.page_geometry_epoch {
            // The reply belongs to a stale layout generation. A fresh paint
            // and query will be scheduled by the existing bounded defer.
            return Ok(());
        }
        self.page_geometry_queried_epoch = Some(generation);
        let Some(geometry) = geometry.filter(|g| g.is_valid() && (i64::from(g.width_twips), i64::from(g.height_twips)) == self.document_extent_twips)
        else {
            // An invalid but typed optional snapshot is not a document
            // failure. Never reopen unsaved content to recover page Fit.
            self.retire_unavailable_page_fit();
            return Ok(());
        };
        self.viewport_page_index = self.viewport_page_index.min(geometry.pages.len() - 1);
        self.zoom_target_page = self.zoom_target_page.min(geometry.pages.len() - 1);
        self.page_geometry = Some(geometry);
        if self.status.as_deref() == Some(i18n::t("Page geometry is unavailable; use manual zoom.")) {
            self.status = None;
            self.repaint_requested = true;
        }
        if self.zoom_preset.is_some() {
            self.repaint_requested = true;
        }
        Ok(())
    }

    pub(crate) fn target_page(&self) -> Option<PageRect> {
        self.page_geometry.as_ref()?.pages.get(self.zoom_target_page).copied()
    }

    /// Choose the largest actual positive page/viewport intersection, never
    /// Writer's constant getPart or an assumed equal-height page index. Keep
    /// the last real visible page across an empty gap; before the first
    /// observation, index zero is the first authoritative returned rectangle.
    pub(crate) fn observe_visible_page(&mut self, atlas: egui::Rect, visible: egui::Rect) -> bool {
        let mut pages_in_view = Vec::new();
        if let Some(geometry) = &self.page_geometry {
            let scale = self.zoom / TWIPS_PER_PIXEL as f32;
            let mut best = 0.0;
            for (index, page) in geometry.pages.iter().enumerate() {
                let intersection = egui::Rect::from_min_size(
                    atlas.min + egui::vec2(page.x as f32, page.y as f32) * scale,
                    egui::vec2(page.width as f32, page.height as f32) * scale,
                )
                .intersect(visible);
                if intersection.is_positive() {
                    pages_in_view.push(index);
                    if intersection.area() > best {
                        best = intersection.area();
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

    pub(crate) fn page_geometry_revision(&self) -> Option<u64> {
        self.page_geometry.as_ref().map(|_| self.page_geometry_epoch)
    }

    /// A page row scrolls the actual canvas only, never sends caret/UNO input.
    /// Revision and exact rectangle protect delayed actions, including a
    /// layout mutation that returns the same physical rectangles.
    pub(crate) fn request_view_page(&mut self, revision: u64, index: usize, page: PageRect) {
        if self.page_geometry_revision() == Some(revision) && self.page_geometry.as_ref().and_then(|g| g.pages.get(index)).copied() == Some(page) {
            self.requested_view_page = Some((revision, index, page));
        }
    }

    pub(crate) fn take_view_page_request(&mut self) -> Option<(usize, PageRect)> {
        let (revision, index, page) = self.requested_view_page.take()?;
        (self.page_geometry_revision() == Some(revision) && self.page_geometry.as_ref()?.pages.get(index).copied() == Some(page))
            .then_some((index, page))
    }

    pub(crate) fn clear_view_page_request(&mut self) {
        self.requested_view_page = None;
    }

    fn apply_events(&mut self, events: Vec<BridgeEvent>) {
        self.apply_events_from(events, MiniSelectionDelivery::Unrelated);
    }

    fn apply_events_from(&mut self, events: Vec<BridgeEvent>, delivery: MiniSelectionDelivery) {
        let mut passive_available = delivery == MiniSelectionDelivery::NextPaint;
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
            if kind == "LOK_CALLBACK_GRAPHIC_SELECTION" {
                self.writer_graphic = parse_writer_graphic_selection(&payload);
                if let Some(gesture) = self.graphic_primary.as_mut()
                    && self.writer_graphic.is_none_or(|receipt| receipt.id != gesture.object)
                {
                    gesture.eligible = false;
                }
                // Even EMPTY is an ambiguous object transition for mini
                // provenance; ordinary clipboard/geometry behavior is unchanged.
                self.mini_selection.fence();
                passive_available = false;
                #[cfg(test)]
                {
                    self.test_graphic_selection_payload = Some(payload.clone());
                }
                if graphic_selection_active(&payload) {
                    self.set_clipboard_selection(ClipboardSelectionVisual::Graphic);
                } else if self.clipboard_selection == ClipboardSelectionVisual::Graphic {
                    // A graphic clearing does not resurrect stale text receipts.
                    self.set_clipboard_selection(ClipboardSelectionVisual::Unknown);
                }
            }
            if kind == "LOK_CALLBACK_TEXT_SELECTION" && self.clipboard_selection != ClipboardSelectionVisual::Graphic {
                // The observed native transition GraphicSelection EMPTY then
                // TextSelection authorizes fresh text; late text while an
                // object is active cannot replace the graphic receipt.
                let (visual, rectangles) = text_selection_geometry(&payload);
                let changed = rectangles != self.selection_rectangles || visual != self.clipboard_selection;
                let passive_receipt = std::mem::take(&mut passive_available);
                let complete_text = visual == ClipboardSelectionVisual::Text && complete_mini_text_rectangles(&payload, &rectangles);
                if passive_receipt && !complete_text {
                    self.mini_selection.fence();
                }
                let mini_delivery = if passive_receipt && complete_text && changed {
                    MiniSelectionDelivery::NextPaint
                } else if delivery == MiniSelectionDelivery::Primary {
                    MiniSelectionDelivery::Primary
                } else {
                    MiniSelectionDelivery::Unrelated
                };
                self.mini_selection.observe(visual, changed, mini_delivery, payload.is_empty());
                self.selection_rectangles = rectangles;
                self.set_clipboard_selection(visual);
                if changed {
                    self.repaint_requested = true;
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
                {
                    let exact_extent = (i64::from(*width_twips), i64::from(*height_twips));
                    if exact_extent != self.document_extent_twips || width != self.document_width_px || height != self.document_height_px {
                        // Retire the previous visual receipt only when actual
                        // geometry changed, even at the same ceil pixel extent.
                        self.mini_selection.fence();
                        passive_available = false;
                        self.retire_selection_geometry();
                        self.repaint_requested = true;
                    }
                    self.document_extent_twips = exact_extent;
                    if width != self.document_width_px || height != self.document_height_px {
                        self.document_width_px = width;
                        self.document_height_px = height;
                        self.tiles.clear();
                        self.tile_geometry_epoch = self.tile_geometry_epoch.wrapping_add(1);
                        self.tile_truncated = false;
                        self.needs_paint = true;
                        self.repaint_requested = true;
                    }
                } else {
                    self.mini_selection.fence();
                    passive_available = false;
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

    fn retire_writer_graphic(&mut self) {
        self.writer_graphic = None;
        if let Some(gesture) = self.graphic_primary.as_mut() {
            gesture.eligible = false;
        }
    }

    /// A moved graphic generation may still commit at its matching release.
    pub(crate) fn graphic_drag_held(&self) -> bool {
        self.canvas_primary.is_some() && self.graphic_primary.is_some_and(|gesture| gesture.moved)
    }

    fn finish_moved_graphic_drag(&mut self) -> Result<(), EngineError> {
        if self.graphic_drag_held() {
            self.cancel_canvas_primary()?;
        }
        Ok(())
    }

    fn retire_selection_geometry(&mut self) {
        self.mini_selection.clear();
        if !self.selection_rectangles.is_empty() {
            self.selection_rectangles.clear();
            self.repaint_requested = true;
        }
    }

    pub(crate) fn mark_edited(&mut self) {
        self.mini_selection.fence();
        self.invalidate_print_preview();
        self.invalidate_page_geometry();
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
        self.mini_selection.fence();
        if text.is_empty() {
            return Ok(());
        }
        // A partially accepted multi-chunk insert must not leave a preview
        // marked current just because a subsequent request failed.
        self.finish_moved_graphic_drag()?;
        self.retire_writer_graphic();
        self.invalidate_print_preview();
        self.prepare_layout_edit();
        let mut accepted_input = false;
        for chunk in utf8_chunks(text, MAX_EXT_TEXT_BYTES.min(4000)) {
            self.retire_selection_geometry();
            let reply = self.session.forward(BridgeRequest::ExtTextInput { event: ExtTextInputKind::Input, text: chunk.to_owned() })?;
            let events = expect_accepted(reply)?;
            self.apply_events(events);
            // Once the core accepts Input, a later End or chunk failure cannot
            // make the preceding edit clean. Arm recovery before either can fail.
            if !accepted_input {
                self.mark_edited();
                accepted_input = true;
            }
            self.retire_selection_geometry();
            let reply = self.session.forward(BridgeRequest::ExtTextInput { event: ExtTextInputKind::End, text: String::new() })?;
            let events = expect_accepted(reply)?;
            self.apply_events(events);
        }
        self.mark_edited();
        Ok(())
    }

    /// Relays one non-text key (Backspace, Delete, arrows, Enter, ...) with a VCL key code and modifier flags.
    pub(crate) fn send_key(&mut self, event: KeyEventKind, key_code: u32, edits: bool, modifiers: u32) -> Result<(), EngineError> {
        self.mini_selection.fence();
        if event == KeyEventKind::KeyInput {
            self.finish_moved_graphic_drag()?;
        }
        let graphic_arrow = event == KeyEventKind::KeyInput
            && !self.read_only_view
            && modifiers == 0
            && (0x0400..=0x0403).contains(&key_code)
            && self.writer_graphic.is_some();
        if event == KeyEventKind::KeyInput {
            if !graphic_arrow {
                self.retire_writer_graphic();
            }
            self.retire_selection_geometry();
        }
        // Raw input can move a selected drawing object (even an arrow),
        // and the bridge may apply a mutation before reporting an error.
        // We cannot prove a forwarded key or its release is paint-neutral.
        // Ordinary raw events affect preview freshness only. A plain arrow
        // on a positively selected Writer graphic is a scoped potential edit.
        self.invalidate_print_preview();
        if edits && event == KeyEventKind::KeyInput {
            self.prepare_layout_edit();
        }
        let reply = self.session.forward(BridgeRequest::Key { event, char_code: 0, key_code, modifiers })?;
        let events = expect_accepted(reply)?;
        self.apply_events(events);
        if graphic_arrow || (edits && event == KeyEventKind::KeyInput) {
            // Native geometry/ModifiedStatus may arrive on a later read, and
            // repeated nudges do not repeat ModifiedStatus. A selected no-op
            // arrow may conservatively mark dirty; ordinary text nav does not.
            self.mark_edited();
        } else {
            self.needs_paint = true;
        }
        Ok(())
    }

    pub(crate) fn send_mouse(&mut self, event: MouseEventKind, x: i32, y: i32, count: i32, button: i32, modifiers: i32) -> Result<(), EngineError> {
        self.mini_selection.fence();
        if event == MouseEventKind::ButtonDown {
            self.finish_moved_graphic_drag()?;
            self.retire_writer_graphic();
        }
        self.send_mouse_from(BridgeRequest::Mouse { event, x, y, count, button, modifiers }, false)
    }

    fn send_mouse_from(&mut self, request: BridgeRequest, primary_reply: bool) -> Result<(), EngineError> {
        let moved = match &request {
            BridgeRequest::Mouse { event: MouseEventKind::Move, x, y, .. } if primary_reply => Some((*x, *y)),
            _ => None,
        };
        // A graphic drag may commit on release, even if no separate Move
        // arrived. Treat any forwarded gesture as potentially changing the
        // PDF; do not infer that a caret click is necessarily an edit.
        self.invalidate_print_preview();
        self.mini_selection.revoke_next_paint();
        let reply = self.session.forward(request)?;
        let events = expect_accepted(reply)?;
        if let Some(point) = moved {
            self.mini_selection.move_to(point);
        }
        self.apply_events_from(events, if primary_reply { MiniSelectionDelivery::Primary } else { MiniSelectionDelivery::Unrelated });
        self.needs_paint = true;
        Ok(())
    }

    pub(crate) fn canvas_primary_active(&self) -> bool {
        self.canvas_primary.is_some()
    }

    /// Only a successful actual primary down starts a generation. Move and
    /// release are bound to that generation, not today's pointer location.
    pub(crate) fn send_canvas_primary(&mut self, event: MouseEventKind, x: i32, y: i32, modifiers: i32) -> Result<(), EngineError> {
        let result = self.send_canvas_primary_inner(event, x, y, modifiers);
        if result.is_err() {
            self.mini_selection.fence();
            self.retire_writer_graphic();
            if self.canvas_primary.is_none() {
                self.graphic_primary = None;
            }
        }
        result
    }

    fn send_canvas_primary_inner(&mut self, event: MouseEventKind, x: i32, y: i32, modifiers: i32) -> Result<(), EngineError> {
        match event {
            MouseEventKind::ButtonDown => {
                self.cancel_canvas_primary()?;
                let selected_here = self.writer_graphic.filter(|receipt| modifiers == 0 && receipt.contains(x, y));
                self.graphic_primary = selected_here.filter(|_| !self.read_only_view).map(|receipt| GraphicPrimaryDrag {
                    object: receipt.id,
                    start: (x, y),
                    eligible: true,
                    moved: false,
                });
                // A confirmed native Read Mode refuses manipulation. A same-hit
                // click/drag can retain the existing selected-object receipt;
                // LOK need not emit another selection callback before Edit.
                // Outside/competing input still retires it normally.
                if selected_here.is_none() {
                    self.retire_writer_graphic();
                }
                self.retire_selection_geometry();
                self.mini_selection.begin((x, y), self.clipboard_selection);
                self.send_mouse_from(BridgeRequest::Mouse { event, x, y, count: 1, button: 0, modifiers }, true)?;
                self.canvas_primary = Some(CanvasPrimaryPoint { x, y, modifiers });
            }
            MouseEventKind::Move => {
                if self.canvas_primary.is_some() {
                    if modifiers != 0 {
                        self.retire_writer_graphic();
                    }
                    let potential_edit =
                        self.graphic_primary.is_some_and(|gesture| gesture.eligible && !gesture.moved && modifiers == 0 && gesture.start != (x, y));
                    self.send_mouse_from(BridgeRequest::Mouse { event, x, y, count: 1, button: 0, modifiers }, true)?;
                    self.canvas_primary = Some(CanvasPrimaryPoint { x, y, modifiers });
                    if potential_edit {
                        if let Some(gesture) = self.graphic_primary.as_mut() {
                            gesture.moved = true;
                        }
                        // Close reads dirty before paint, and LOK can commit
                        // only at Up. Keep recovery authority while held.
                        self.mark_edited();
                    }
                }
            }
            MouseEventKind::ButtonUp => {
                if self.canvas_primary.take().is_some() {
                    let moved = self.graphic_primary.take().is_some_and(|gesture| gesture.moved);
                    self.send_mouse_from(BridgeRequest::Mouse { event, x, y, count: 1, button: 0, modifiers }, true)?;
                    self.mini_selection.finish((x, y), !self.selection_rectangles.is_empty(), self.clipboard_selection);
                    if moved {
                        self.mark_edited();
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn clear_mini_selection(&mut self) {
        self.mini_selection.interrupt();
    }

    /// Competing UI input retires only mini presentation evidence, never the
    /// actual accepted native primary generation or its matching release.
    pub(crate) fn fence_mini_selection(&mut self) {
        self.mini_selection.fence();
    }

    /// Missing installed pre-input receipt cannot authorize the new passive
    /// presentation path. Keep the original primary receipt behavior intact.
    pub(crate) fn fence_passive_mini_selection(&mut self) {
        self.mini_selection.fence_passive();
    }

    pub(crate) fn mini_selection_anchor(&self) -> Option<(i32, i32)> {
        (!self.canvas_primary_active() && self.clipboard_selection == ClipboardSelectionVisual::Text && !self.selection_rectangles.is_empty())
            .then_some(self.mini_selection.anchor)
            .flatten()
    }

    /// Close only a known accepted generation if the platform drops its up
    /// (focus loss, pointer disappearance, or a canvas hidden by a modal).
    pub(crate) fn cancel_canvas_primary(&mut self) -> Result<(), EngineError> {
        self.mini_selection.interrupt();
        let moved = self.graphic_primary.take().is_some_and(|gesture| gesture.moved);
        if let Some(point) = self.canvas_primary.take() {
            self.mini_selection.fence();
            self.send_mouse(MouseEventKind::ButtonUp, point.x, point.y, 1, 0, point.modifiers)?;
            if moved {
                self.mark_edited();
            }
        }
        Ok(())
    }

    /// Relays one allowlisted `.uno:*` command (Copy/Cut/Undo/Redo/SelectAll/Bold/Italic/Underline).
    pub(crate) fn send_command(&mut self, command: &str, args: Option<String>) -> Result<(), EngineError> {
        self.finish_moved_graphic_drag()?;
        if command != ".uno:Copy" {
            self.retire_writer_graphic();
        }
        if command == ".uno:Copy" {
            self.mini_selection.interrupt();
        } else {
            self.mini_selection.fence();
            self.retire_selection_geometry();
        }
        if is_mutating_command(command) {
            self.invalidate_print_preview();
            self.prepare_layout_edit();
        }
        let reply = self.session.forward(BridgeRequest::Command { command: command.to_owned(), args })?;
        let events = expect_accepted(reply)?;
        self.apply_events(events);
        if matches!(command, ".uno:Undo" | ".uno:Redo") {
            // The ordered action can restore a different page style. It does
            // not report which style was affected, so no tracked proof remains.
            self.clear_tracked_page_format();
        }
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
        self.document_extent_twips = (info.width_twips, info.height_twips);
        self.page_geometry_unsupported = false;
        self.invalidate_page_geometry();
        self.tiles.clear();
        self.tile_geometry_epoch = self.tile_geometry_epoch.wrapping_add(1);
        self.tile_invalidation_streak = 0;
        self.needs_paint = true;
        self.refresh_tiles()
    }

    /// Reads the current selection and applies bridge events returned with the State reply.
    fn read_selection(&mut self) -> Result<(String, bool), EngineError> {
        self.mini_selection.interrupt();
        let (selection, truncated, events) = self.session.selection_text_with_events()?;
        self.apply_events(events);
        Ok((selection, truncated))
    }

    fn set_clipboard_selection(&mut self, visual: ClipboardSelectionVisual) {
        if visual != ClipboardSelectionVisual::Graphic {
            self.retire_writer_graphic();
        }
        if visual != ClipboardSelectionVisual::Text {
            self.selection_rectangles.clear();
        }
        if matches!(visual, ClipboardSelectionVisual::Graphic | ClipboardSelectionVisual::Unknown) {
            self.mini_selection.fence();
        }
        if visual == ClipboardSelectionVisual::None {
            self.mini_selection.anchor = None;
        }
        if self.clipboard_selection != visual {
            self.clipboard_selection = visual;
            self.repaint_requested = true;
        }
    }

    /// Reads the visible selection for OS Copy/Cut, rejecting an oversized/truncated selection.
    pub(crate) fn selected_text(&mut self) -> Result<Option<String>, EngineError> {
        let (selection, truncated) = self.read_selection()?;
        if selection.is_empty() {
            if self.clipboard_selection != ClipboardSelectionVisual::Graphic {
                self.set_clipboard_selection(ClipboardSelectionVisual::None);
            }
            return Ok(None);
        }
        if truncated || selection.len() >= MAX_SELECTION_BYTES {
            return Err(EngineError::InvalidDocument("selection is too large to copy safely".into()));
        }
        // The explicit action queried actual plaintext; no paint-time query
        // or guessed selection. Never replace a current object receipt.
        if self.clipboard_selection != ClipboardSelectionVisual::Graphic {
            self.set_clipboard_selection(ClipboardSelectionVisual::Text);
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
        self.finish_moved_graphic_drag()?;
        self.require_publication_durability()?;
        self.invalidate_print_preview();
        self.mini_selection.fence();
        let ended_read_mode = self.read_only_view || self.view_mode_unconfirmed();
        let restored = match self.session.restore_draft() {
            Ok(restored) => restored,
            Err(error) => {
                if !self.session.native_view_generation_ready() {
                    self.read_only_view = false;
                    self.canvas_primary = None;
                    self.graphic_primary = None;
                    self.set_clipboard_selection(ClipboardSelectionVisual::Unknown);
                    self.command_search_canvas_keys.clear();
                    self.core_crashed = true;
                }
                return Err(error);
            }
        };
        if !restored {
            return Err(EngineError::InvalidDocument("no recovery draft is available".into()));
        }
        // The successfully reopened core starts in native editable mode.
        self.read_only_view = false;
        // The old core generation no longer exists after restoration.
        self.clear_tracked_page_format();
        self.canvas_primary = None;
        self.graphic_primary = None;
        self.set_clipboard_selection(ClipboardSelectionVisual::Unknown);
        self.recovery_dialog = false;
        self.recovery_draft_present = true;
        self.last_edit = None;
        self.core_crashed = false;
        self.command_search_canvas_keys.clear(); // restored draft replaced the native generation
        self.refresh_geometry()?;
        self.status = Some(i18n::t(if ended_read_mode { "Recovery draft restored; Read Mode ended." } else { "Recovery draft restored" }).to_owned());
        Ok(())
    }

    pub(crate) fn discard_recovery_draft(&mut self) -> Result<(), EngineError> {
        self.finish_moved_graphic_drag()?;
        self.require_publication_durability()?;
        self.mini_selection.fence();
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

    fn clear_tracked_page_format(&mut self) {
        self.page_size = None;
        self.page_orientation_known = false;
        // Keep the historical fallback orientation used by the size command;
        // only the gallery's claim of knowledge is withdrawn.
    }

    fn send_page_format_command(&mut self, command: &str, args: String) -> Result<(), EngineError> {
        let result = self.send_command(command, Some(args));
        // These pinned bridge errors occur before postUnoCommand. Any other
        // failure lacks that proof and cannot retain a known gallery choice.
        if let Err(error) = &result
            && !matches!(error, EngineError::Bridge { code, .. }
                if matches!(code.as_str(), "invalid_args" | "invalid_command" | "command_not_allowed" | "unsupported"))
        {
            self.clear_tracked_page_format();
        }
        result
    }

    /// Changes page orientation on the current page style via strict `.uno:Orientation`
    /// `isLandscape` boolean, preserving the current paper size.
    pub(crate) fn set_page_orientation(&mut self, orientation: PageOrientation) -> Result<(), EngineError> {
        self.collapse_page_style_selection()?;
        let landscape = orientation == PageOrientation::Landscape;
        self.send_page_format_command(".uno:Orientation", bool_args("isLandscape", landscape))?;
        self.page_orientation = orientation;
        self.page_orientation_known = true;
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
        self.send_page_format_command(".uno:AttributePageSize", paper_format_args(size.code()))?;
        self.page_size = Some(size);
        // Size can change orientation before the acknowledged second command.
        self.page_orientation_known = false;
        self.send_page_format_command(".uno:Orientation", bool_args("isLandscape", self.page_orientation == PageOrientation::Landscape))?;
        self.page_orientation_known = true;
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
        self.mini_selection.interrupt();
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
            self.clear_zoom_preset();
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
        self.mini_selection.interrupt();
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
        self.invalidate_print_preview();
        self.prepare_layout_edit();
        self.send_command(".uno:ExecuteSearch", Some(args))?;
        self.mark_edited();
        self.find_status = Some(i18n::t("Replaced 1 match").to_owned());
        Ok(true)
    }

    pub(crate) fn replace_all(&mut self) -> Result<(), EngineError> {
        let query = self.query_checked()?;
        let replacement = self.replacement_checked()?;
        let args = replace_args(&query, &replacement, false, 3);
        self.invalidate_print_preview();
        self.prepare_layout_edit();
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
        if self.view_mode_unconfirmed() {
            self.set_read_only_view(false)?;
        }
        let (text, truncated) = self.read_bounded_document_text()?;
        if self.read_only_view {
            self.set_read_only_view(false)?;
        }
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

    /// Only take ownership with a current exact native capability receipt and
    /// a reported windowed viewport. An unavailable capability/metadata must
    /// leave native state alone, even if a prior request was ours.
    pub(crate) fn sync_focus_viewport(&mut self, ctx: &egui::Context, fullscreen: Option<bool>) {
        // An embedded fallback child renders inside a different viewport. Its
        // input metadata describes the host; it cannot own that host's window.
        if ctx.viewport_id() != self.viewport_id {
            return;
        }
        if self.text_fallback || self.backstage.is_some() {
            self.focus_mode = false;
        }
        if crate::focus_fullscreen::current(ctx, self.viewport_id) != crate::focus_fullscreen::Capability::NativeReported || fullscreen.is_none() {
            // A later receipt cannot prove what happened while authority was
            // missing. Keep this active Focus interval local-only rather than
            // silently taking fullscreen when the capability returns.
            self.focus_viewport = self.focus_mode.then_some(FocusViewport::LocalOnly);
            return;
        }
        if !self.focus_mode {
            self.release_focus_viewport(ctx, fullscreen);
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

    /// The minimal native strip is truthful only while the exact viewport
    /// reports fullscreen and this Focus interval owns or borrows that mode.
    /// A latched local-only interval never upgrades merely on metadata return.
    pub(crate) fn native_focus_strip_active(&self, ctx: &egui::Context, fullscreen: Option<bool>) -> bool {
        self.focus_mode
            && fullscreen == Some(true)
            && crate::focus_fullscreen::current(ctx, self.viewport_id) == crate::focus_fullscreen::Capability::NativeReported
            && matches!(self.focus_viewport, Some(FocusViewport::Borrowed | FocusViewport::Owned { acknowledged: true }))
    }

    /// Release a single owned request. A pending request must be cancelled even
    /// while the host still reports windowed; an acknowledged mode already
    /// externally restored needs no further command.
    fn release_focus_viewport(&mut self, ctx: &egui::Context, fullscreen: Option<bool>) {
        if let Some(FocusViewport::Owned { acknowledged }) = self.focus_viewport.take()
            && (!acknowledged || fullscreen != Some(false))
        {
            ctx.send_viewport_cmd_to(self.viewport_id, egui::ViewportCommand::Fullscreen(false));
        }
    }

    pub(crate) fn view_mode_unconfirmed(&self) -> bool {
        self.session.native_view_mode() == NativeViewMode::Unconfirmed && self.session.native_view_generation_ready()
    }

    fn retire_unconfirmed_view_chrome(&mut self) {
        self.read_only_view = false;
        if self.view_mode_unconfirmed() {
            self.focus_mode = false;
            self.outline_view = false;
            if self.draft_view {
                self.draft_view = false;
                self.draft_truncated = false;
                self.fallback_lines.clear();
                self.fallback_index = 0;
                self.fallback_scroll_to = None;
            }
        }
    }

    /// A view transition must release any accepted primary at its last exact
    /// native coordinate before changing native view permissions.
    pub(crate) fn set_read_only_view(&mut self, enabled: bool) -> Result<(), EngineError> {
        if self.read_only_view == enabled && self.session.native_view_mode() != NativeViewMode::Unconfirmed {
            return Ok(());
        }
        self.cancel_canvas_primary()?;
        match self.session.set_view_read_only(enabled) {
            Ok(reply) => {
                self.apply_events(reply.events);
                self.read_only_view = enabled;
                self.needs_paint = true;
                self.repaint_requested = true;
                Ok(())
            }
            Err(error) => {
                // Complete wrong receipt leaves a live but unconfirmed view;
                // never label it a confirmed Read or Edit mode.
                if matches!(error, EngineError::ViewModeUnconfirmed) {
                    self.retire_unconfirmed_view_chrome();
                }
                Err(error)
            }
        }
    }

    /// Exits any auxiliary view (Read/Focus/Outline/Draft); returns whether one was active.
    pub(crate) fn exit_auxiliary_views(&mut self) -> Result<bool, EngineError> {
        let active = self.read_only_view || self.focus_mode || self.outline_view || self.draft_view || self.view_mode_unconfirmed();
        if self.read_only_view || self.view_mode_unconfirmed() {
            self.set_read_only_view(false)?;
        }
        if self.draft_view {
            self.draft_view = false;
            self.draft_truncated = false;
            self.fallback_lines.clear();
            self.fallback_index = 0;
            self.fallback_scroll_to = None;
        }
        self.focus_mode = false;
        self.outline_view = false;
        Ok(active)
    }

    /// Toggles the bounded read-only Outline view (truthful text outline, no fake heading jump).
    pub(crate) fn toggle_outline_view(&mut self) -> Result<(), EngineError> {
        if self.outline_view {
            self.outline_view = false;
            return Ok(());
        }
        if self.view_mode_unconfirmed() {
            self.set_read_only_view(false)?;
        }
        self.refresh_navigation_outline()?;
        if self.read_only_view {
            self.set_read_only_view(false)?;
        }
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
        self.mini_selection.interrupt();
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

    pub(crate) fn ordered_command_completion_uncertain(&self) -> bool {
        self.session.ordered_command_completion_uncertain()
    }

    pub(crate) fn text_input_completion_uncertain(&self) -> bool {
        self.session.text_input_completion_uncertain()
    }

    pub(crate) fn publication_durability_unconfirmed(&self) -> bool {
        self.publication_uncertain || self.session.publication_durability_unconfirmed()
    }

    fn require_publication_durability(&self) -> Result<(), EngineError> {
        if self.publication_durability_unconfirmed() {
            Err(EngineError::PublicationDurabilityUnconfirmed { path: self.path.clone(), cause: None })
        } else {
            Ok(())
        }
    }

    fn publication_uncertainty_notice(&mut self, path: &Path) -> Notice {
        self.invalidate_print_preview();
        self.publication_uncertain = true;
        self.path = path.to_owned();
        self.name = path.file_name().and_then(|name| name.to_str()).unwrap_or("Untitled").to_owned();
        // Stop the timer, but keep the live document dirty and all recovery/seed files.
        self.last_edit = None;
        self.recovery_draft_present |= self.session.recovery_draft_exists();
        let notice = Notice {
            title: i18n::t("Save publication uncertain").to_owned(),
            body: i18n::t("The destination link or rename completed, but directory durability could not be confirmed. The file may be visible now, but is not confirmed saved. Further saving and automatic recovery are paused. Close and reopen the destination after checking it and any previous recovery drafts; those drafts were kept.").to_owned(),
        };
        self.status = Some(notice.title.clone());
        self.dialog = Some(notice.clone());
        notice
    }

    fn observe_save_error(&mut self, error: EngineError) -> EngineError {
        if let EngineError::PublicationDurabilityUnconfirmed { path, .. } = &error {
            self.publication_uncertainty_notice(path);
        }
        error
    }

    pub(crate) fn save(&mut self) -> Result<PathBuf, EngineError> {
        self.finish_moved_graphic_drag()?;
        self.require_publication_durability()?;
        if self.is_untitled() {
            return Err(EngineError::InvalidDocument("a new document needs a Save As destination".into()));
        }
        self.mini_selection.fence();
        match self.session.execute(Command::Save).map_err(|error| self.observe_save_error(error))? {
            CommandResult::Saved(path) => {
                self.after_save(&path);
                self.record_verified_save(&path);
                Ok(path)
            }
            other => Err(EngineError::InvalidReply(format!("unexpected save result: {other:?}"))),
        }
    }

    pub(crate) fn save_as(&mut self, path: &Path, confirmed: Option<&Overwrite>) -> Result<PathBuf, EngineError> {
        self.finish_moved_graphic_drag()?;
        self.require_publication_durability()?;
        self.mini_selection.fence();
        let saved = self.session.save_as_checked(path, confirmed).map_err(|error| self.observe_save_error(error))?;
        self.invalidate_print_preview();
        self.path = saved.clone();
        self.name = saved.file_name().and_then(|name| name.to_str()).unwrap_or("Untitled").to_owned();
        if self.untitled_seed.as_deref() != Some(saved.as_path()) {
            self.release_untitled_seed();
        }
        self.after_save(&saved);
        self.record_verified_save(&saved);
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

    pub(crate) fn save_authority_status(&self) -> SaveAuthorityStatus {
        SaveAuthorityStatus {
            publication_unconfirmed: self.publication_durability_unconfirmed(),
            ordered_command_uncertain: self.ordered_command_completion_uncertain(),
            text_input_uncertain: self.text_input_completion_uncertain(),
            confirmed: ConfirmedSaveAuthority {
                baseline_verified: self.session.destination_baseline_verified(),
                recovery_ownership_verified: self.session.recovery_ownership_verified(),
                source_cache_current: self.session.source_cache_current(),
            },
        }
    }

    pub(crate) fn save_authority_warning(&self) -> bool {
        self.save_authority_status().has_warning()
    }

    fn record_verified_save(&mut self, path: &Path) {
        if self.publication_durability_unconfirmed() {
            self.publication_uncertainty_notice(path);
            return;
        }
        self.record_confirmed_save_authority(
            path,
            ConfirmedSaveAuthority {
                baseline_verified: self.session.destination_baseline_verified(),
                recovery_ownership_verified: self.session.recovery_ownership_verified(),
                source_cache_current: self.session.source_cache_current(),
            },
        );
    }

    pub(crate) fn record_confirmed_save_authority(&mut self, path: &Path, authority: ConfirmedSaveAuthority) {
        let ConfirmedSaveAuthority { baseline_verified: baseline, recovery_ownership_verified: ownership, source_cache_current: source } = authority;
        if baseline && ownership && source {
            self.record_version_snapshot(path);
            if self.dialog.as_ref().is_some_and(|notice| notice.title == i18n::t("Saved with recovery cache warning")) {
                self.dialog = None;
            }
            return;
        }

        self.recovery_draft_present = self.session.recovery_draft_exists();
        let (title, mut body) = if !baseline {
            (
                i18n::t("Saved with destination verification warning"),
                i18n::t("The write to disk completed, but the current destination could not be verified against the saved content. Reopen the saved document before further saving or recovery. Any previous recovery drafts were kept.").to_owned(),
            )
        } else if !ownership {
            (
                i18n::t("Saved with recovery ownership warning"),
                i18n::t("The write to disk completed, but the distinct destination's recovery draft may belong to another session. Reopen the destination and resolve its recovery draft explicitly before further saving or recovery. Any previous recovery drafts were kept.").to_owned(),
            )
        } else {
            (
                i18n::t("Saved with recovery cache warning"),
                i18n::t("The document was saved to disk, but its private recovery cache could not be refreshed. Reopen the saved document before continuing. AutoSave and automatic restart are paused; any previous recovery drafts were kept.").to_owned(),
            )
        };
        if !baseline && !ownership {
            body.push(' ');
            body.push_str(i18n::t("The destination's recovery ownership also could not be verified; resolve its draft explicitly."));
        }
        if (!baseline || !ownership) && !source {
            body.push(' ');
            body.push_str(i18n::t("The private recovery cache also could not be refreshed."));
        }
        let notice = Notice { title: title.to_owned(), body };
        self.status = Some(notice.title.clone());
        self.dialog = Some(notice);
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
        self.finish_moved_graphic_drag()?;
        self.mini_selection.fence();
        let saved = self.session.export_pdf_checked(path, confirmed)?;
        self.action_panel = None;
        self.status = Some(i18n::t("Exported PDF").to_owned());
        Ok(saved)
    }

    /// Writes a recovery draft if the document is dirty; called by the autosave timer.
    pub(crate) fn autosave_if_due(&mut self, now: Instant) -> Result<bool, EngineError> {
        let autosave = self.autosave_enabled();
        self.session.set_autosave(autosave);
        if !autosave || self.graphic_drag_held() {
            return Ok(false);
        }
        self.require_publication_durability()?;
        let Some(last) = self.last_edit else { return Ok(false) };
        if now.saturating_duration_since(last) < AUTOSAVE_DELAY {
            return Ok(false);
        }
        if self.core_crashed {
            self.last_edit = None;
            return Ok(false);
        }
        self.mini_selection.fence();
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
        self.finish_moved_graphic_drag()?;
        self.require_publication_durability()?;
        self.mini_selection.fence();
        let result = self.session.discard_draft();
        if result.is_ok() {
            self.recovery_draft_present = false;
            self.status = Some(i18n::t("Recovery draft discarded").to_owned());
        }
        result
    }

    /// Maps engine errors to clear UI notices and records core crashes in the breaker.
    pub(crate) fn handle_error(&mut self, error: EngineError) -> Notice {
        self.mini_selection.fence();
        let was_read_mode = self.read_only_view;
        let mut notice = match &error {
            EngineError::SourceChanged => {
                let autosave = self.autosave_enabled();
                self.session.set_autosave(autosave);
                let mut recovery_validation_failed = false;
                let mut recovery_export_failed = false;
                let mut recovery_authority_failed = false;
                if autosave {
                    match self.session.autosave() {
                        Ok(true) => self.recovery_draft_present = true,
                        Err(EngineError::Core(_) | EngineError::Protocol(_) | EngineError::InvalidReply(_)) => {
                            self.core_crashed = true;
                            self.read_only_view = false;
                            self.command_search_canvas_keys.clear(); // stopped native generation
                            let _ = self.session.record_core_crash();
                        }
                        Err(EngineError::PublicationDurabilityUnconfirmed { path, .. }) => return self.publication_uncertainty_notice(&path),
                        Err(EngineError::InvalidRecoveryPackage(_) | EngineError::RecoveryValidationLimit(_)) => recovery_validation_failed = true,
                        Err(EngineError::InvalidExportReceipt(_)) => recovery_export_failed = true,
                        Err(EngineError::DestinationBaselineUnverified | EngineError::RecoveryOwnershipUnverified | EngineError::RecoverySourceStale) => recovery_authority_failed = true,
                        Ok(false) | Err(_) => {}
                    }
                }
                let body = if recovery_validation_failed {
                    i18n::t("The file changed on disk. Overwriting is blocked. AutoSave could not update the recovery draft because the new package is invalid or exceeds validation limits. Any previous draft was kept. Use Save As to keep your work in a new file.")
                } else if recovery_export_failed {
                    i18n::t("The file changed on disk. Overwriting is blocked. AutoSave could not verify the generated recovery export. Any previous draft was kept. Use Save As to keep your work in a new file.")
                } else if recovery_authority_failed {
                    i18n::t("The file changed on disk. Overwriting is blocked. AutoSave is paused because recovery authority could not be verified. Any previous draft was kept. Close and reopen the saved document after checking recovery.")
                } else if autosave {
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
                self.read_only_view = false;
                self.clear_tracked_page_format();
                self.canvas_primary = None;
                self.graphic_primary = None;
                self.set_clipboard_selection(ClipboardSelectionVisual::Unknown);
                // A stopped/restarted bridge cannot own old key releases.
                self.command_search_canvas_keys.clear();
                self.invalidate_print_preview();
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
            EngineError::OrderedCommandCompletionUncertain => {
                self.read_only_view = false;
                self.clear_tracked_page_format();
                self.canvas_primary = None;
                self.graphic_primary = None;
                self.retire_writer_graphic();
                self.invalidate_print_preview();
                self.core_crashed = true;
                self.command_search_canvas_keys.clear(); // engine already stopped
                self.last_edit = None;
                self.recovery_draft_present |= self.session.recovery_draft_exists();
                let command_body = i18n::t("The last document command may not have completed. The document core has been stopped. Unsaved edits may not be recoverable. Saving and automatic recovery are paused; previous recovery drafts were kept. Close and reopen the document after checking recovery.");
                if self.publication_durability_unconfirmed() {
                    let path = self.path.clone();
                    let mut notice = self.publication_uncertainty_notice(&path);
                    notice.body.push(' ');
                    notice.body.push_str(command_body);
                    notice
                } else {
                    Notice { title: i18n::t("Command completion uncertain").to_owned(), body: command_body.to_owned() }
                }
            }
            EngineError::TextInputCompletionUncertain => {
                self.read_only_view = false;
                self.clear_tracked_page_format();
                self.canvas_primary = None;
                self.graphic_primary = None;
                self.set_clipboard_selection(ClipboardSelectionVisual::Unknown);
                self.invalidate_print_preview();
                self.core_crashed = true;
                self.command_search_canvas_keys.clear(); // engine already stopped
                self.last_edit = None;
                self.recovery_draft_present |= self.session.recovery_draft_exists();
                let text_body = i18n::t("The last text input may not have completed. The document core has been stopped. Recent typing and other unsaved edits may not be recoverable. Saving and automatic recovery are paused; any previous recovery drafts were kept. Close the document after checking recovery. If it was previously saved, reopen it to choose recovery. A new unsaved document may not be recoverable.");
                if self.publication_durability_unconfirmed() {
                    let path = self.path.clone();
                    let mut notice = self.publication_uncertainty_notice(&path);
                    notice.body.push(' ');
                    notice.body.push_str(text_body);
                    notice
                } else {
                    Notice { title: i18n::t("Text input completion uncertain").to_owned(), body: text_body.to_owned() }
                }
            }
            EngineError::PublicationDurabilityUnconfirmed { path, .. } => self.publication_uncertainty_notice(path),
            EngineError::DestinationBaselineUnverified => Notice {
                title: i18n::t("Destination verification unavailable").to_owned(),
                body: i18n::t("Further saving and automatic recovery are paused because the last published destination could not be verified. Close and reopen the saved document. Any previous recovery drafts were kept.").to_owned(),
            },
            EngineError::DestinationRecoveryExists => Notice {
                title: i18n::t("Destination has a recovery draft").to_owned(),
                body: i18n::t(
                    "Save As is blocked to protect the destination's recovery draft. Choose another filename, or open the destination and recover its draft first. Your current document and recovery draft are unchanged.",
                )
                .to_owned(),
            },
            EngineError::RecoverySourceStale => Notice {
                title: i18n::t("Recovery cache unavailable").to_owned(),
                body: i18n::t("AutoSave and recovery restart are paused because the private source cache is stale. Save again if the document is still open, or close and reopen the saved document. Any previous recovery drafts were kept.").to_owned(),
            },
            EngineError::InvalidExportReceipt(_) | EngineError::InvalidExportPackage(_) => Notice {
                title: i18n::t("Export verification failed").to_owned(),
                body: i18n::t("The generated export could not be verified. No file or recovery draft was published. Your live document and any previous recovery draft were kept. Retry the operation.").to_owned(),
            },
            EngineError::ExportValidationLimit(_) => Notice {
                title: i18n::t("Document export exceeds validation limits").to_owned(),
                body: i18n::t("The generated document exceeds safe validation limits. No file was published. Your live document and any previous recovery draft were kept. Reduce the document size or embedded resources, or use Save As to choose another suitable format.").to_owned(),
            },
            EngineError::InvalidRecoveryPackage(_) | EngineError::RecoveryValidationLimit(_) => Notice {
                title: i18n::t("Recovery draft not updated").to_owned(),
                body: i18n::t("The new recovery package is invalid or exceeds validation limits. Any previous recovery draft was kept. Your original document is unchanged by AutoSave.").to_owned(),
            },
            EngineError::InvalidRecoveryRestorePackage(_) | EngineError::RecoveryRestoreValidationLimit(_) => Notice {
                title: i18n::t("Recovery draft could not be restored").to_owned(),
                body: i18n::t("The recovery draft is invalid or exceeds safe validation limits. It was kept. Your original document was not changed.").to_owned(),
            },
            EngineError::RecoveryOwnershipUnverified => Notice {
                title: i18n::t("Destination recovery ownership unavailable").to_owned(),
                body: i18n::t("Saving and recovery are paused because a distinct destination's recovery draft may belong to another session. Close and reopen the destination, then resolve its recovery draft explicitly. Any previous recovery drafts were kept.").to_owned(),
            },
            EngineError::Bridge { code, .. } if code == "selection_collapse_unconfirmed" => Notice {
                title: i18n::t("Text insertion paused").to_owned(),
                body: i18n::t("The document did not confirm the cursor movement. No text was inserted by this request. Click where you want to type and retry.").to_owned(),
            },
            EngineError::ViewModeUnavailable => Notice {
                title: i18n::t("Read Mode unavailable").to_owned(),
                body: if self.view_mode_unconfirmed() {
                    i18n::t("The native view rejected the request. Editing remains paused until the view mode can be confirmed.").to_owned()
                } else {
                    i18n::t("The native document view does not support this mode request. The previous confirmed view is unchanged.").to_owned()
                },
            },
            EngineError::ViewModeUnconfirmed => {
                self.retire_unconfirmed_view_chrome();
                Notice {
                    title: i18n::t("View mode unconfirmed").to_owned(),
                    body: if self.session.native_view_generation_ready() {
                        i18n::t("The native view mode could not be confirmed. Editing and pointer input are paused; live changes and recovery were kept. Retry Read Mode or Return to Print Layout before editing.").to_owned()
                    } else {
                        i18n::t("The native document view is unavailable. Editing is paused. Close and reopen the document after checking recovery.").to_owned()
                    },
                }
            }
            EngineError::Recovery(_) => Notice {
                title: i18n::t("Recovery draft warning").to_owned(),
                body: i18n::tf("The recovery draft could not be written: {detail}", &[("detail", &error.to_string())]),
            },
            _ => Notice {
                title: i18n::t("Document operation failed").to_owned(),
                body: i18n::tf("The operation failed: {detail}", &[("detail", &error.to_string())]),
            },
        };
        if was_read_mode
            && matches!(error, EngineError::Core(_) | EngineError::Protocol(_) | EngineError::InvalidReply(_))
            && self.session.native_view_generation_ready()
            && !self.core_crashed
        {
            notice.body.push(' ');
            notice.body.push_str(i18n::t("The reopened document starts in Print Layout; Read Mode ended."));
        }
        self.status = Some(notice.title.clone());
        self.dialog = Some(notice.clone());
        notice
    }

    pub(crate) fn close(&mut self) {
        let _ = self.finish_moved_graphic_drag();
        self.mini_selection.fence();
        let _ = self.session.execute(Command::Close);
        self.release_untitled_seed();
        if let Some(preview) = self.print_preview.take() {
            preview.cleanup();
        }
    }

    fn release_untitled_seed(&mut self) {
        let seed = self.untitled_seed.take();
        let original = self.untitled_seed_baseline.take();
        if let (Some(seed), Some(original)) = (seed, original) {
            self.session.cleanup_untitled_seed(&seed, &original);
        }
    }

    pub(crate) fn mark_untitled(&mut self, seed: PathBuf, serial: u64) {
        self.untitled_seed_baseline = Some(self.session.baseline().clone());
        self.untitled_seed = Some(seed);
        self.name = format!("Untitled-{serial}");
        self.status = Some(i18n::t("New blank document").to_owned());
    }

    pub(crate) fn is_untitled(&self) -> bool {
        self.untitled_seed.is_some() && !self.publication_durability_unconfirmed()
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

    /// Generate a local temporary PDF with checked completion envelope and published identity;
    /// never accept an arbitrary
    /// preview/cleanup destination. A failed export keeps the preceding file.
    pub(crate) fn generate_print_preview(&mut self) -> Result<PathBuf, EngineError> {
        self.finish_moved_graphic_drag()?;
        self.mini_selection.fence();
        let receipt = self.session.generate_print_preview()?;
        let path = receipt.path().to_owned();
        let preview = PrintPreviewFile { receipt, generated_at: SystemTime::now(), stale: false };
        if let Some(previous) = self.print_preview.replace(preview) {
            previous.cleanup();
        }
        self.status = Some(i18n::t("Print preview PDF generated").to_owned());
        Ok(path)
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
            | ".uno:Orientation"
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
    fn save_authority_warning_projection_priority_and_snapshot_guard() {
        for bits in 0_u8..64 {
            let status = SaveAuthorityStatus {
                publication_unconfirmed: bits & 1 != 0,
                ordered_command_uncertain: bits & 2 != 0,
                text_input_uncertain: bits & 32 != 0,
                confirmed: ConfirmedSaveAuthority {
                    baseline_verified: bits & 4 == 0,
                    recovery_ownership_verified: bits & 8 == 0,
                    source_cache_current: bits & 16 == 0,
                },
            };
            assert_eq!(status.has_warning(), bits != 0);
            assert_eq!(status.can_snapshot(false, false), bits == 0);
            assert!(!status.can_snapshot(true, false));
            assert!(!status.can_snapshot(false, true));
            let names = [
                "Save publication uncertain",
                "Command completion uncertain",
                "Destination verification unavailable",
                "Destination recovery ownership unavailable",
                "Recovery cache unavailable",
                "Text input completion uncertain",
            ];
            let expected: Vec<_> =
                names.into_iter().enumerate().filter(|(index, _)| bits & (1 << index) != 0).map(|(_, name)| i18n::t(name)).collect();
            let expected_detail = (!expected.is_empty()).then(|| {
                format!("{}. {}", expected.join(" • "), i18n::t("Check any previous recovery drafts before closing or reopening the document."))
            });
            assert_eq!(status.warning_detail(), expected_detail);
        }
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
    fn mini_selection_requires_fresh_accepted_drag_geometry() {
        use ClipboardSelectionVisual::{Graphic, None, Text, Unknown};
        use MiniSelectionDelivery::{Primary, Unrelated};
        let mut origin = MiniSelectionOrigin::default();
        origin.observe(Text, true, Unrelated, false);
        assert!(origin.anchor.is_none());
        origin.begin((10, 20), Text);
        origin.move_to((100, 20));
        origin.observe(Text, true, Primary, false);
        origin.finish((100, 20), true, Text);
        assert!(origin.anchor.is_none(), "prior selection without a clear is ambiguous");
        origin.begin((10, 20), Text);
        origin.observe(None, true, Primary, true);
        origin.move_to((100, 20));
        origin.observe(Text, true, Primary, false);
        assert!(origin.anchor.is_none(), "never during the held gesture");
        origin.finish((100, 20), true, Text);
        assert_eq!(origin.anchor, Some((100, 20)));
        origin.observe(Text, false, Unrelated, false);
        assert_eq!(origin.anchor, Some((100, 20)));
        origin.observe(Text, true, Unrelated, false);
        assert!(origin.anchor.is_none(), "changed late selection is not pointer evidence");
        for visual in [Graphic, Unknown] {
            origin.begin((10, 20), None);
            origin.move_to((100, 20));
            origin.observe(Text, true, Primary, false);
            origin.observe(visual, true, Primary, false);
            origin.finish((100, 20), true, Text);
            assert!(origin.anchor.is_none());
        }
        origin.begin((10, 20), None);
        origin.move_to((100, 20));
        origin.finish((100, 20), false, None);
        origin.observe(Text, true, Unrelated, false);
        assert!(origin.anchor.is_none(), "late paint receipt after release must not promote");
        origin.begin((10, 20), None);
        origin.observe(Text, true, Primary, false);
        origin.finish((10, 20), true, Text);
        assert!(origin.anchor.is_none(), "click alone must not promote");
        origin.begin((10, 20), None);
        origin.observe(Text, true, Primary, false);
        origin.move_to((100, 20));
        origin.finish((100, 20), true, Text);
        assert!(origin.anchor.is_none(), "a stale down receipt cannot qualify a later drag");
    }

    #[test]
    fn mini_passive_move_budget_is_immediate_single_and_rearmed_only_by_actual_caret() {
        use ClipboardSelectionVisual::{None, Text};
        use MiniSelectionDelivery::{NextPaint, Primary, Unrelated};
        let mut origin = MiniSelectionOrigin::default();
        let start = (10, 20);
        let end = (100, 20);
        origin.begin(start, None);
        origin.move_to(start);
        assert!(!origin.take_next_paint(true), "implicit same-point Move has no budget");
        origin.move_to((35, 20));
        assert!(!origin.take_next_paint(true), "current displacement below threshold");
        origin.move_to(end);
        assert!(origin.take_next_paint(true));
        assert!(!origin.take_next_paint(true), "one immediate actual request only");
        origin.observe(Text, true, NextPaint, false);
        origin.finish(end, true, Text);
        assert_eq!(origin.anchor, Some(end));
        assert!(origin.passive_fenced, "prior displaced generation has delayed-receipt debt");

        origin.begin(start, None);
        origin.move_to(end);
        assert!(!origin.take_next_paint(true));
        origin.observe(Text, true, Unrelated, false);
        origin.finish(end, true, Text);
        assert!(origin.anchor.is_none(), "prior displaced pointer cannot lend passive provenance");

        // Passive empty or an initial known visual None cannot rearm a debt.
        origin.begin(start, None);
        origin.observe(None, false, Unrelated, true);
        origin.finish(start, false, None);
        assert!(origin.passive_fenced);
        // A matching actual click with a genuine primary empty receipt may.
        origin.begin(start, None);
        origin.observe(None, false, Primary, true);
        origin.finish(start, false, None);
        assert!(!origin.passive_fenced);

        origin.begin(start, None);
        origin.move_to(end);
        origin.revoke_next_paint(); // an actual intervening request
        assert!(!origin.take_next_paint(true));
        origin.observe(Text, true, Unrelated, false);
        origin.finish(end, true, Text);
        assert!(origin.anchor.is_none());

        // An actual primary receipt route remains available while fenced.
        origin.begin(start, None);
        origin.move_to(end);
        assert!(!origin.take_next_paint(true));
        origin.observe(Text, true, Primary, false);
        origin.finish(end, true, Text);
        assert_eq!(origin.anchor, Some(end));
    }

    #[test]
    fn mini_passive_empty_aborted_and_second_changed_receipts_fail_closed() {
        use ClipboardSelectionVisual::{None, Text};
        use MiniSelectionDelivery::{NextPaint, Unrelated};
        let start = (10, 20);
        let end = (100, 20);
        for mode in ["empty", "same-point", "return-near-start", "not-held", "second-changed", "aborted", "competing"] {
            let mut origin = MiniSelectionOrigin::default();
            origin.begin(start, None);
            origin.move_to(end);
            match mode {
                "empty" => {
                    assert!(origin.take_next_paint(true)); // valid paint, no selection callback
                    assert!(!origin.take_next_paint(true));
                    origin.observe(Text, true, Unrelated, false);
                }
                "same-point" => {
                    origin.move_to(end);
                    assert!(!origin.take_next_paint(true));
                }
                "return-near-start" => {
                    origin.move_to((25, 20));
                    assert!(!origin.take_next_paint(true));
                }
                "not-held" => assert!(!origin.take_next_paint(false)),
                "second-changed" => {
                    assert!(origin.take_next_paint(true));
                    origin.observe(Text, true, NextPaint, false);
                    origin.observe(Text, true, Unrelated, false);
                }
                "aborted" => {
                    origin.interrupt();
                    origin.begin(start, None);
                    origin.move_to(end);
                    assert!(!origin.take_next_paint(true));
                    origin.observe(Text, true, Unrelated, false);
                }
                "competing" => {
                    origin.fence();
                    origin.begin(start, None);
                    origin.move_to(end);
                    assert!(!origin.take_next_paint(true));
                    origin.observe(Text, true, Unrelated, false);
                }
                _ => unreachable!(),
            }
            origin.finish(end, true, Text);
            assert!(origin.anchor.is_none(), "{mode}");
        }
    }

    #[test]
    fn mini_passive_only_latest_accepted_move_and_matching_release_can_qualify() {
        use ClipboardSelectionVisual::{None, Text};
        use MiniSelectionDelivery::{NextPaint, Primary};
        for mode in ["later-empty", "different-up", "primary-still-fresh"] {
            let mut origin = MiniSelectionOrigin::default();
            origin.begin((10, 20), None);
            origin.move_to((100, 20));
            assert!(origin.take_next_paint(true));
            origin.observe(Text, true, NextPaint, false);
            if mode == "primary-still-fresh" {
                origin.observe(Text, true, Primary, false);
            }
            if mode != "different-up" {
                origin.move_to((160, 20));
                assert!(origin.take_next_paint(true)); // valid next paint, no selection callback
            }
            origin.finish((160, 20), true, Text);
            assert_eq!(origin.anchor.is_some(), mode == "primary-still-fresh", "{mode}");
        }
    }

    #[test]
    fn mini_passive_payload_must_be_complete_without_changing_ordinary_geometry() {
        let complete = "100,200,300,40; 100,250,300,40";
        let (_, rectangles) = text_selection_geometry(complete);
        assert!(complete_mini_text_rectangles(complete, &rectangles));
        for partial in ["100,200,300,40; malformed", "100,200,300,40;", "100,200,300,40; 1,2,0,4"] {
            let (visual, rectangles) = text_selection_geometry(partial);
            assert_eq!(visual, ClipboardSelectionVisual::Text, "ordinary useful fragments unchanged");
            assert!(!complete_mini_text_rectangles(partial, &rectangles));
        }
        let oversized = format!("{}1,2,3,4", " ".repeat(4096));
        let (_, rectangles) = text_selection_geometry(&oversized);
        assert!(!complete_mini_text_rectangles(&oversized, &rectangles));
    }

    #[test]
    fn actual_selection_rectangles_are_positive_bounded_and_capped() {
        let (visual, rects) = text_selection_geometry("1724,1724,1912,331; 0,8,12,20; -1,2,3,4; 1,2,0,4; 2147483647,1,50,1; 1,2,3; 1,2,3,4,5");
        assert_eq!(visual, ClipboardSelectionVisual::Text);
        assert_eq!(rects, [[1724, 1724, 1912, 331], [0, 8, 12, 20]]);
        assert_eq!(text_selection_geometry(&"1,2,3,4;".repeat(200)).1.len(), 128);
        assert!(text_selection_geometry("EMPTY").1.is_empty());
    }

    #[test]
    fn clipboard_selection_visual_requires_valid_geometry_or_explicit_graphic() {
        use ClipboardSelectionVisual::{None, Text, Unknown};
        for payload in ["", "  \n ", " EMPTY "] {
            assert_eq!(text_selection_visual(payload), None);
        }
        for payload in ["malformed rectangle", "100,200,0,40", "100,200,300,-1", "100,200,300,40,50", "2147483647,0,40,40"] {
            assert_eq!(text_selection_visual(payload), Unknown);
        }
        assert_eq!(text_selection_visual("100, 200, 300, 40"), Text);
        assert_eq!(text_selection_visual("100,200,300,40; 100,250,300,40"), Text);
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
            ".uno:Orientation",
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
    #[test]
    fn viewport_region_handles_zoom_edges_and_bounded_wide_grids() {
        let page = egui::Rect::from_min_size(egui::pos2(-30.0, 10.0), egui::vec2(4000.0, 5000.0));
        let clip = egui::Rect::from_min_max(egui::pos2(-30.0, 10.0), egui::pos2(226.0, 266.0));
        for zoom in [0.25, 1.0, 4.0] {
            assert_eq!(TileRegion::from_viewport(page, clip, zoom).keys(10000, 20000).0, vec![(0, 0, 1024, 1024)]);
        }
        let edge = egui::Rect::from_min_max(page.min + egui::vec2(1024.0, 1024.0), page.min + egui::vec2(1025.0, 1027.0));
        assert_eq!(TileRegion::from_viewport(page, edge, 1.0).keys(1025, 1027), (vec![(1024, 1024, 1, 3)], false));
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(TileRegion::from_viewport(page, clip, bad).keys(10000, 20000).0.is_empty());
        }
        let (keys, limited) = TileRegion::from_viewport(page, page, 0.25).keys(16000, 20000);
        assert_eq!(keys.len(), MAX_TILES);
        assert!(limited);
    }
}
