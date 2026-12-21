//! Clean-room vector icons drawn by code (no external asset files or third-party marks).
//!
//! The glyphs are original geometric drawings following common UI conventions (folders, magnifiers,
//! alignment bars, etc.) and are painted in the colour the craft-ui control supplies.

use egui::{Color32, FontFamily, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, pos2};
use pho_ui::contract::{MemoKey, MemoProps};
use pho_ui::primitives::{Glyph, IconSpec};
use pho_ui::style::UiTokens;

use crate::commands::CommandId;
use crate::document::BackstagePage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiIcon {
    AppMark,
    Save,
    SaveAs,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Bold,
    Italic,
    Underline,
    Strikeout,
    GrowFont,
    ShrinkFont,
    FontFamily,
    FontColor,
    Highlight,
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignJustify,
    Bullet,
    Numbering,
    IndentIncrease,
    IndentDecrease,
    HangingIndent,
    SpacingIncrease,
    SpacingDecrease,
    ParagraphStyle,
    LineSpacing,
    SubScript,
    SuperScript,
    ClearFormatting,
    FormattingMarks,
    FormatPainter,
    FontSize,
    ZoomOut,
    ZoomIn,
    ZoomReset,
    ZoomPageWidth,
    ZoomPage,
    DiscardDraft,
    Find,
    Replace,
    NewBlank,
    PrintPreview,
    NavPane,
    StylesPane,
    ReadMode,
    FocusMode,
    OutlineView,
    DraftView,
    WebLayout,
    SideBySide,
    SplitView,
    VerticalRuler,
    PageGaps,
    GoToPage,
    WordCount,
    FontParagraph,
    PageBreak,
    Table,
    Picture,
    Link,
    CoverPage,
    BlankPage,
    PageMargins,
    Landscape,
    Portrait,
    PageSize,
    Toc,
    Footnote,
    Comments,
    TrackChanges,
    Spelling,
    Ruler,
    TableDesign,
    TableLayout,
    PictureFormat,
    Back,
    File,
    Open,
    Recent,
    Info,
    Options,
    Close,
    Check,
    Warning,
    Error,
    More,
    Language,
    Saved,
    Modified,
    AutoSave,
    Search,
    Refresh,
    Pin,
    Window,
    ThemeLight,
    ThemeDark,
    ThemeSystem,
    NewDocument,
    Sample,
    Home,
    Print,
    ExportPdf,
    Help,
    Edit,
    Filter,
    Play,
    Pause,
    ChevronDown,
    ChevronUp,
}

const GLYPH_COUNT: usize = UiIcon::ChevronUp as usize + 1;
static GLYPHS: [UiIcon; GLYPH_COUNT] = [
    UiIcon::AppMark,
    UiIcon::Save,
    UiIcon::SaveAs,
    UiIcon::Undo,
    UiIcon::Redo,
    UiIcon::Cut,
    UiIcon::Copy,
    UiIcon::Paste,
    UiIcon::SelectAll,
    UiIcon::Bold,
    UiIcon::Italic,
    UiIcon::Underline,
    UiIcon::Strikeout,
    UiIcon::GrowFont,
    UiIcon::ShrinkFont,
    UiIcon::FontFamily,
    UiIcon::FontColor,
    UiIcon::Highlight,
    UiIcon::AlignLeft,
    UiIcon::AlignCenter,
    UiIcon::AlignRight,
    UiIcon::AlignJustify,
    UiIcon::Bullet,
    UiIcon::Numbering,
    UiIcon::IndentIncrease,
    UiIcon::IndentDecrease,
    UiIcon::HangingIndent,
    UiIcon::SpacingIncrease,
    UiIcon::SpacingDecrease,
    UiIcon::ParagraphStyle,
    UiIcon::LineSpacing,
    UiIcon::SubScript,
    UiIcon::SuperScript,
    UiIcon::ClearFormatting,
    UiIcon::FormattingMarks,
    UiIcon::FormatPainter,
    UiIcon::FontSize,
    UiIcon::ZoomOut,
    UiIcon::ZoomIn,
    UiIcon::ZoomReset,
    UiIcon::ZoomPageWidth,
    UiIcon::ZoomPage,
    UiIcon::DiscardDraft,
    UiIcon::Find,
    UiIcon::Replace,
    UiIcon::NewBlank,
    UiIcon::PrintPreview,
    UiIcon::NavPane,
    UiIcon::StylesPane,
    UiIcon::ReadMode,
    UiIcon::FocusMode,
    UiIcon::OutlineView,
    UiIcon::DraftView,
    UiIcon::WebLayout,
    UiIcon::SideBySide,
    UiIcon::SplitView,
    UiIcon::VerticalRuler,
    UiIcon::PageGaps,
    UiIcon::GoToPage,
    UiIcon::WordCount,
    UiIcon::FontParagraph,
    UiIcon::PageBreak,
    UiIcon::Table,
    UiIcon::Picture,
    UiIcon::Link,
    UiIcon::CoverPage,
    UiIcon::BlankPage,
    UiIcon::PageMargins,
    UiIcon::Landscape,
    UiIcon::Portrait,
    UiIcon::PageSize,
    UiIcon::Toc,
    UiIcon::Footnote,
    UiIcon::Comments,
    UiIcon::TrackChanges,
    UiIcon::Spelling,
    UiIcon::Ruler,
    UiIcon::TableDesign,
    UiIcon::TableLayout,
    UiIcon::PictureFormat,
    UiIcon::Back,
    UiIcon::File,
    UiIcon::Open,
    UiIcon::Recent,
    UiIcon::Info,
    UiIcon::Options,
    UiIcon::Close,
    UiIcon::Check,
    UiIcon::Warning,
    UiIcon::Error,
    UiIcon::More,
    UiIcon::Language,
    UiIcon::Saved,
    UiIcon::Modified,
    UiIcon::AutoSave,
    UiIcon::Search,
    UiIcon::Refresh,
    UiIcon::Pin,
    UiIcon::Window,
    UiIcon::ThemeLight,
    UiIcon::ThemeDark,
    UiIcon::ThemeSystem,
    UiIcon::NewDocument,
    UiIcon::Sample,
    UiIcon::Home,
    UiIcon::Print,
    UiIcon::ExportPdf,
    UiIcon::Help,
    UiIcon::Edit,
    UiIcon::Filter,
    UiIcon::Play,
    UiIcon::Pause,
    UiIcon::ChevronDown,
    UiIcon::ChevronUp,
];

impl MemoProps for UiIcon {
    fn key(&self, key: &mut MemoKey) {
        key.write_u32(0x5048_4f49);
        key.write_u32(*self as u32);
    }
}

impl Glyph for UiIcon {
    fn paint(&self, painter: &Painter, _tokens: &UiTokens, rect: Rect, color: Color32, _mirrored: bool) {
        let side = rect.width().min(rect.height()).max(1.0) * 1.38;
        let origin = rect.center() - egui::vec2(side / 2.0, side / 2.0);
        let p = |x: f32, y: f32| pos2(origin.x + x * side / 24.0, origin.y + y * side / 24.0);
        let stroke_width = (side / 14.0).clamp(1.1, 2.0);
        let stroke = Stroke::new(stroke_width, color);
        let line = |a: (f32, f32), b: (f32, f32)| {
            painter.line_segment([p(a.0, a.1), p(b.0, b.1)], stroke);
        };
        let poly = |pts: &[(f32, f32)]| {
            for pair in pts.windows(2) {
                painter.line_segment([p(pair[0].0, pair[0].1), p(pair[1].0, pair[1].1)], stroke);
            }
        };
        let rect_of = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_max(p(x, y), p(x + w, y + h));
        let outline = |x: f32, y: f32, w: f32, h: f32| {
            painter.rect_stroke(rect_of(x, y, w, h), 1.6, stroke, StrokeKind::Inside);
        };
        let fill = |x: f32, y: f32, w: f32, h: f32| {
            painter.rect_filled(rect_of(x, y, w, h), 1.2, color);
        };
        let dot = |x: f32, y: f32, radius: f32| {
            painter.circle_filled(p(x, y), radius * side / 24.0, color);
        };
        let ring = |x: f32, y: f32, radius: f32| {
            painter.circle_stroke(p(x, y), radius * side / 24.0, stroke);
        };
        let glyph = |x: f32, y: f32, size: f32, text: &str| {
            let max_width = side * 21.0 / 24.0;
            let mut font_size = side * size / 24.0;
            for _ in 0..4 {
                let galley = painter.layout_no_wrap(text.to_owned(), FontId::new(font_size, FontFamily::Proportional), color);
                if galley.size().x <= max_width {
                    let center = p(x, y);
                    painter.galley(center - galley.size() / 2.0, galley, color);
                    return;
                }
                font_size *= (max_width / galley.size().x).max(0.1);
            }
        };
        let hbars = |rows: &[(f32, f32, f32)]| {
            for (y, x1, x2) in rows {
                line((*x1, *y), (*x2, *y));
            }
        };
        let page = |x: f32, y: f32, w: f32, h: f32| {
            outline(x, y, w, h);
        };
        let magnifier = |cx: f32, cy: f32| {
            ring(cx, cy, 5.0);
            line((cx + 3.4, cy + 3.4), (cx + 8.0, cy + 8.0));
        };
        let arrow_right = |x: f32, y: f32, len: f32| {
            line((x, y), (x + len, y));
            poly(&[(x + len - 3.0, y - 3.0), (x + len, y), (x + len - 3.0, y + 3.0)]);
        };
        let arrow_left = |x: f32, y: f32, len: f32| {
            line((x, y), (x - len, y));
            poly(&[(x - len + 3.0, y - 3.0), (x - len, y), (x - len + 3.0, y + 3.0)]);
        };
        let arrow_up = |x: f32, y: f32, len: f32| {
            line((x, y), (x, y - len));
            poly(&[(x - 3.0, y - len + 3.0), (x, y - len), (x + 3.0, y - len + 3.0)]);
        };
        let arrow_down = |x: f32, y: f32, len: f32| {
            line((x, y), (x, y + len));
            poly(&[(x - 3.0, y + len - 3.0), (x, y + len), (x + 3.0, y + len - 3.0)]);
        };
        let arc = |cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32| {
            let pts: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let angle = a0 + (a1 - a0) * i as f32 / 16.0;
                    p(cx + rx * angle.cos(), cy + ry * angle.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
        };

        match self {
            UiIcon::AppMark => {
                outline(4.0, 3.0, 16.0, 18.0);
                poly(&[(13.0, 3.0), (20.0, 10.0), (13.0, 10.0), (13.0, 3.0)]);
                line((7.0, 13.0), (17.0, 13.0));
                line((7.0, 16.5), (14.0, 16.5));
            }
            UiIcon::Save => {
                outline(4.0, 4.0, 16.0, 16.0);
                line((8.0, 4.0), (8.0, 9.0));
                outline(7.0, 13.0, 10.0, 6.5);
            }
            UiIcon::SaveAs => {
                outline(3.5, 4.0, 13.0, 16.0);
                poly(&[(7.0, 4.0), (7.0, 9.0), (12.5, 9.0)]);
                poly(&[(12.0, 16.0), (18.5, 9.5), (21.0, 12.0), (14.5, 18.5), (11.5, 19.0)]);
            }
            UiIcon::Undo => {
                poly(&[(8.0, 8.0), (15.0, 8.0), (19.0, 12.0), (15.0, 16.0), (8.0, 16.0)]);
                poly(&[(11.0, 5.0), (8.0, 8.0), (11.0, 11.0)]);
            }
            UiIcon::Redo => {
                poly(&[(16.0, 8.0), (9.0, 8.0), (5.0, 12.0), (9.0, 16.0), (16.0, 16.0)]);
                poly(&[(13.0, 5.0), (16.0, 8.0), (13.0, 11.0)]);
            }
            UiIcon::Cut => {
                ring(7.0, 18.0, 2.7);
                ring(17.0, 18.0, 2.7);
                line((9.0, 15.7), (18.0, 5.0));
                line((15.0, 15.7), (6.0, 5.0));
            }
            UiIcon::Copy => {
                outline(4.0, 4.0, 11.0, 14.0);
                outline(9.0, 7.0, 11.0, 13.0);
            }
            UiIcon::Paste => {
                outline(5.0, 4.0, 14.0, 17.0);
                outline(9.0, 2.5, 6.0, 4.0);
                line((8.0, 11.0), (16.0, 11.0));
                line((8.0, 15.0), (14.0, 15.0));
            }
            UiIcon::SelectAll => {
                poly(&[(4.0, 8.0), (4.0, 4.0), (8.0, 4.0)]);
                poly(&[(16.0, 4.0), (20.0, 4.0), (20.0, 8.0)]);
                poly(&[(20.0, 16.0), (20.0, 20.0), (16.0, 20.0)]);
                poly(&[(8.0, 20.0), (4.0, 20.0), (4.0, 16.0)]);
                poly(&[(8.0, 12.0), (11.0, 15.0), (17.0, 9.0)]);
            }
            UiIcon::Bold => {
                glyph(12.0, 11.7, 21.0, "B");
            }
            UiIcon::Italic => {
                line((10.0, 5.0), (16.0, 5.0));
                line((8.0, 19.0), (14.0, 19.0));
                line((13.0, 5.0), (10.0, 19.0));
            }
            UiIcon::Underline => {
                glyph(12.0, 10.0, 19.0, "U");
                line((7.0, 20.0), (17.0, 20.0));
            }
            UiIcon::Strikeout => {
                glyph(12.0, 12.0, 19.0, "S");
                line((5.0, 12.0), (19.0, 12.0));
            }
            UiIcon::GrowFont => {
                glyph(10.0, 15.0, 17.0, "A");
                line((17.0, 7.0), (17.0, 13.0));
                line((14.0, 10.0), (20.0, 10.0));
            }
            UiIcon::ShrinkFont => {
                glyph(10.0, 15.0, 17.0, "A");
                line((14.0, 10.0), (20.0, 10.0));
            }
            UiIcon::FontFamily => {
                glyph(9.0, 12.0, 18.0, "A");
                glyph(16.0, 13.0, 15.0, "a");
            }
            UiIcon::FontColor => {
                glyph(12.0, 10.5, 18.0, "A");
                fill(5.0, 18.0, 14.0, 2.6);
            }
            UiIcon::Highlight => {
                poly(&[(6.0, 17.0), (15.0, 8.0), (18.0, 11.0), (9.0, 20.0), (5.0, 20.0), (6.0, 17.0)]);
                line((5.0, 5.0), (10.0, 5.0));
                line((12.0, 4.0), (19.0, 4.0));
            }
            UiIcon::AlignLeft => hbars(&[(6.0, 4.0, 20.0), (10.0, 4.0, 15.0), (14.0, 4.0, 20.0), (18.0, 4.0, 13.0)]),
            UiIcon::AlignCenter => hbars(&[(6.0, 4.0, 20.0), (10.0, 7.0, 17.0), (14.0, 5.0, 19.0), (18.0, 7.0, 17.0)]),
            UiIcon::AlignRight => hbars(&[(6.0, 4.0, 20.0), (10.0, 9.0, 20.0), (14.0, 4.0, 20.0), (18.0, 11.0, 20.0)]),
            UiIcon::AlignJustify => hbars(&[(6.0, 4.0, 20.0), (10.0, 4.0, 20.0), (14.0, 4.0, 20.0), (18.0, 4.0, 20.0)]),
            UiIcon::Bullet => {
                for y in [7.0, 12.0, 17.0] {
                    dot(5.5, y, 1.4);
                    line((9.0, y), (20.0, y));
                }
            }
            UiIcon::Numbering => {
                glyph(5.5, 7.0, 10.0, "1");
                glyph(5.5, 12.0, 10.0, "2");
                glyph(5.5, 17.0, 10.0, "3");
                hbars(&[(7.0, 9.0, 20.0), (12.0, 9.0, 20.0), (17.0, 9.0, 20.0)]);
            }
            UiIcon::IndentIncrease => {
                hbars(&[(6.0, 10.0, 20.0), (10.0, 10.0, 17.0), (14.0, 10.0, 20.0), (18.0, 10.0, 15.0)]);
                arrow_right(4.0, 12.0, 5.0);
            }
            UiIcon::IndentDecrease => {
                hbars(&[(6.0, 10.0, 20.0), (10.0, 10.0, 17.0), (14.0, 10.0, 20.0), (18.0, 10.0, 15.0)]);
                arrow_left(9.0, 12.0, 5.0);
            }
            UiIcon::HangingIndent => {
                hbars(&[(6.0, 10.0, 17.0), (10.0, 10.0, 20.0), (14.0, 10.0, 20.0), (18.0, 10.0, 16.0)]);
                arrow_left(9.0, 7.0, 5.0);
            }
            UiIcon::SpacingIncrease => {
                hbars(&[(5.0, 9.0, 20.0), (19.0, 9.0, 20.0)]);
                arrow_up(5.0, 16.0, 5.0);
                arrow_down(5.0, 9.0, 5.0);
            }
            UiIcon::SpacingDecrease => {
                hbars(&[(5.0, 9.0, 20.0), (19.0, 9.0, 20.0)]);
                arrow_up(5.0, 10.0, 4.0);
                arrow_down(5.0, 15.0, 4.0);
            }
            UiIcon::ParagraphStyle => glyph(12.0, 12.0, 24.0, "¶"),
            UiIcon::LineSpacing => {
                hbars(&[(5.0, 10.0, 20.0), (9.0, 10.0, 17.0), (13.0, 10.0, 20.0), (17.0, 10.0, 18.0), (21.0, 10.0, 16.0)]);
                line((5.0, 7.0), (5.0, 18.0));
                poly(&[(3.0, 9.0), (5.0, 7.0), (7.0, 9.0)]);
                poly(&[(3.0, 16.0), (5.0, 18.0), (7.0, 16.0)]);
            }
            UiIcon::SubScript => {
                glyph(10.0, 10.5, 19.0, "x");
                glyph(17.5, 18.0, 10.0, "2");
            }
            UiIcon::SuperScript => {
                glyph(10.0, 13.5, 19.0, "x");
                glyph(17.5, 6.5, 10.0, "2");
            }
            UiIcon::ClearFormatting => {
                glyph(10.0, 12.0, 19.0, "A");
                poly(&[(4.0, 20.0), (18.0, 4.0)]);
            }
            UiIcon::FormattingMarks => {
                glyph(10.0, 12.0, 22.0, "¶");
                line((17.0, 5.0), (17.0, 20.0));
            }
            UiIcon::FormatPainter => {
                outline(5.0, 4.0, 9.0, 5.0);
                poly(&[(9.5, 9.0), (14.0, 9.0), (14.0, 13.0), (11.0, 13.0)]);
                line((11.0, 13.0), (11.0, 20.0));
            }
            UiIcon::FontSize => {
                glyph(9.0, 15.0, 15.0, "A");
                glyph(16.5, 16.0, 12.0, "A");
            }
            UiIcon::ZoomOut | UiIcon::ZoomIn => {
                magnifier(10.0, 10.0);
                line((6.5, 10.0), (13.5, 10.0));
                if matches!(self, UiIcon::ZoomIn) {
                    line((10.0, 6.5), (10.0, 13.5));
                }
            }
            UiIcon::ZoomReset => {
                glyph(12.0, 12.0, 10.0, "1:1");
            }
            UiIcon::ZoomPageWidth => {
                outline(3.0, 7.0, 18.0, 10.0);
                line((5.0, 12.0), (19.0, 12.0));
                poly(&[(7.0, 10.0), (5.0, 12.0), (7.0, 14.0)]);
                poly(&[(17.0, 10.0), (19.0, 12.0), (17.0, 14.0)]);
            }
            UiIcon::ZoomPage => {
                outline(6.0, 4.0, 12.0, 16.0);
                poly(&[(3.0, 7.0), (6.0, 4.0), (9.0, 7.0)]);
                poly(&[(3.0, 17.0), (6.0, 20.0), (9.0, 17.0)]);
                poly(&[(15.0, 7.0), (18.0, 4.0), (21.0, 7.0)]);
                poly(&[(15.0, 17.0), (18.0, 20.0), (21.0, 17.0)]);
            }
            UiIcon::DiscardDraft => {
                outline(6.0, 7.0, 12.0, 14.0);
                line((4.0, 7.0), (20.0, 7.0));
                poly(&[(9.0, 7.0), (9.0, 4.0), (15.0, 4.0), (15.0, 7.0)]);
                line((10.0, 11.0), (10.0, 17.0));
                line((14.0, 11.0), (14.0, 17.0));
            }
            UiIcon::Find => magnifier(10.0, 10.0),
            UiIcon::Replace => {
                magnifier(9.0, 9.0);
                arrow_right(12.0, 18.0, 8.0);
            }
            UiIcon::NewBlank | UiIcon::NewDocument => {
                page(5.0, 3.5, 12.0, 17.0);
                line((16.5, 15.0), (22.0, 15.0));
                line((19.2, 12.0), (19.2, 18.0));
            }
            UiIcon::PrintPreview | UiIcon::Print => {
                outline(6.0, 3.0, 12.0, 6.0);
                outline(3.0, 9.0, 18.0, 8.0);
                outline(7.0, 15.0, 10.0, 6.0);
                line((6.0, 12.0), (8.0, 12.0));
            }
            UiIcon::NavPane => {
                outline(3.5, 5.0, 17.0, 14.0);
                line((9.0, 5.0), (9.0, 19.0));
                line((5.5, 8.5), (7.2, 8.5));
                line((5.5, 12.0), (7.2, 12.0));
            }
            UiIcon::StylesPane => {
                outline(3.5, 5.0, 17.0, 14.0);
                line((15.0, 5.0), (15.0, 19.0));
                line((16.7, 8.5), (18.4, 8.5));
            }
            UiIcon::ReadMode | UiIcon::FocusMode => {
                poly(&[(3.0, 12.0), (8.0, 7.5), (12.0, 7.0), (16.0, 7.5), (21.0, 12.0), (16.0, 16.5), (12.0, 17.0), (8.0, 16.5), (3.0, 12.0)]);
                ring(12.0, 12.0, 3.0);
            }
            UiIcon::OutlineView => {
                dot(4.5, 6.5, 1.1);
                line((8.0, 6.5), (20.0, 6.5));
                dot(8.0, 12.0, 1.1);
                line((11.5, 12.0), (20.0, 12.0));
                dot(8.0, 17.5, 1.1);
                line((11.5, 17.5), (20.0, 17.5));
            }
            UiIcon::DraftView => {
                hbars(&[(5.0, 4.0, 20.0), (9.0, 4.0, 17.0), (13.0, 4.0, 20.0), (17.0, 4.0, 15.0)]);
                line((4.0, 20.0), (20.0, 20.0));
            }
            UiIcon::WebLayout => {
                ring(12.0, 12.0, 8.0);
                line((4.0, 12.0), (20.0, 12.0));
                painter.add(egui::Shape::ellipse_stroke(p(12.0, 12.0), egui::vec2(side * 4.0 / 24.0, side * 8.0 / 24.0), stroke));
            }
            UiIcon::SideBySide => {
                outline(3.5, 5.0, 7.5, 14.0);
                outline(13.0, 5.0, 7.5, 14.0);
            }
            UiIcon::SplitView => {
                outline(4.0, 4.5, 16.0, 15.0);
                for y in [7.0, 11.0, 15.0] {
                    line((12.0, y), (12.0, y + 2.0));
                }
            }
            UiIcon::VerticalRuler => {
                outline(7.0, 3.0, 10.0, 18.0);
                for y in [6.0, 9.0, 12.0, 15.0, 18.0] {
                    let len = if (y as i32) % 6 == 0 { 4.0 } else { 2.5 };
                    line((7.0, y), (7.0 + len, y));
                }
            }
            UiIcon::PageGaps => {
                page(4.0, 3.0, 14.0, 7.0);
                page(4.0, 14.0, 14.0, 7.0);
                line((8.0, 12.0), (20.0, 12.0));
            }
            UiIcon::GoToPage => {
                page(5.0, 4.0, 12.0, 16.0);
                arrow_right(13.5, 17.0, 7.0);
            }
            UiIcon::WordCount => glyph(12.0, 12.0, 11.0, "123"),
            UiIcon::FontParagraph => {
                glyph(10.0, 10.5, 17.0, "A");
                glyph(17.0, 15.0, 13.0, "¶");
            }
            UiIcon::PageBreak => {
                outline(4.0, 3.0, 16.0, 6.0);
                outline(4.0, 15.0, 16.0, 6.0);
                for x in [4.0, 9.0, 14.0] {
                    line((x, 12.0), (x + 2.5, 12.0));
                }
            }
            UiIcon::Table | UiIcon::TableDesign | UiIcon::TableLayout => {
                outline(3.5, 4.5, 17.0, 15.0);
                line((3.5, 9.5), (20.5, 9.5));
                line((3.5, 14.5), (20.5, 14.5));
                line((9.0, 4.5), (9.0, 19.5));
                line((15.0, 4.5), (15.0, 19.5));
            }
            UiIcon::Picture | UiIcon::PictureFormat | UiIcon::Sample => {
                outline(3.5, 5.0, 17.0, 14.0);
                dot(8.5, 9.5, 1.6);
                poly(&[(4.5, 17.0), (9.5, 12.0), (13.0, 15.0), (16.0, 11.5), (20.0, 16.0)]);
            }
            UiIcon::Link => {
                painter.add(egui::Shape::ellipse_stroke(p(8.0, 12.0), egui::vec2(side * 4.5 / 24.0, side * 2.8 / 24.0), stroke));
                painter.add(egui::Shape::ellipse_stroke(p(16.0, 12.0), egui::vec2(side * 4.5 / 24.0, side * 2.8 / 24.0), stroke));
                line((10.5, 12.0), (13.5, 12.0));
            }
            UiIcon::CoverPage | UiIcon::BlankPage => {
                page(5.0, 3.5, 14.0, 17.0);
                if matches!(self, UiIcon::CoverPage) {
                    fill(7.0, 6.0, 10.0, 4.0);
                }
            }
            UiIcon::PageMargins => {
                outline(4.0, 3.5, 16.0, 17.0);
                for x in [7.5, 16.5] {
                    line((x, 6.5), (x, 17.5));
                }
                for y in [7.0, 17.0] {
                    line((7.5, y), (16.5, y));
                }
            }
            UiIcon::Landscape | UiIcon::Portrait | UiIcon::PageSize => {
                let (x, y, w, h) = if matches!(self, UiIcon::Landscape) { (3.5, 6.0, 17.0, 12.0) } else { (6.0, 3.5, 12.0, 17.0) };
                outline(x, y, w, h);
                if matches!(self, UiIcon::PageSize) {
                    line((3.0, 12.0), (21.0, 12.0));
                }
            }
            UiIcon::Toc => {
                glyph(5.5, 7.0, 10.0, "T");
                hbars(&[(6.0, 9.0, 20.0), (11.0, 9.0, 17.0), (16.0, 9.0, 20.0), (20.0, 9.0, 15.0)]);
            }
            UiIcon::Footnote => {
                page(6.0, 3.5, 12.0, 17.0);
                line((8.0, 16.0), (16.0, 16.0));
                glyph(14.0, 12.0, 9.0, "1");
            }
            UiIcon::Comments => {
                poly(&[(4.0, 5.0), (20.0, 5.0), (20.0, 16.0), (11.0, 16.0), (7.0, 20.0), (7.0, 16.0), (4.0, 16.0), (4.0, 5.0)]);
                hbars(&[(8.0, 8.0, 16.0), (12.0, 8.0, 14.0)]);
            }
            UiIcon::TrackChanges => {
                page(5.0, 3.5, 12.0, 17.0);
                arrow_up(18.0, 20.0, 12.0);
                arrow_down(21.0, 8.0, 4.0);
            }
            UiIcon::Spelling => {
                glyph(10.0, 11.0, 11.0, "ABC");
                poly(&[(14.0, 17.0), (17.0, 20.0), (22.0, 13.0)]);
            }
            UiIcon::Ruler => {
                outline(3.0, 8.0, 18.0, 8.0);
                for x in [6.0, 9.0, 12.0, 15.0, 18.0] {
                    let len = if (x as i32) % 6 == 0 { 4.0 } else { 2.5 };
                    line((x, 8.0), (x, 8.0 + len));
                }
            }
            UiIcon::Back => {
                arrow_left(18.0, 12.0, 12.0);
            }
            UiIcon::File => {
                page(5.0, 3.5, 14.0, 17.0);
                poly(&[(14.0, 3.5), (19.0, 8.5), (14.0, 8.5), (14.0, 3.5)]);
                line((8.0, 12.5), (16.0, 12.5));
                line((8.0, 16.0), (14.0, 16.0));
            }
            UiIcon::Open => {
                poly(&[(3.0, 8.0), (3.0, 18.0), (19.0, 18.0), (21.0, 10.0), (7.0, 10.0), (5.0, 6.0), (3.0, 6.0), (3.0, 8.0)]);
            }
            UiIcon::Recent => {
                ring(12.0, 12.0, 8.0);
                poly(&[(12.0, 7.0), (12.0, 12.0), (16.0, 14.0)]);
            }
            UiIcon::Info | UiIcon::Help => {
                ring(12.0, 12.0, 8.0);
                if matches!(self, UiIcon::Info) {
                    dot(12.0, 8.0, 1.1);
                    line((12.0, 11.0), (12.0, 16.5));
                } else {
                    glyph(12.0, 12.0, 16.0, "?");
                }
            }
            UiIcon::Options => {
                ring(12.0, 12.0, 5.0);
                for (dx, dy) in [(0.0, -8.0), (0.0, 8.0), (-8.0, 0.0), (8.0, 0.0), (5.7, 5.7), (5.7, -5.7), (-5.7, 5.7), (-5.7, -5.7)] {
                    line((12.0 + dx * 0.7, 12.0 + dy * 0.7), (12.0 + dx, 12.0 + dy));
                }
            }
            UiIcon::Close => {
                line((6.0, 6.0), (18.0, 18.0));
                line((18.0, 6.0), (6.0, 18.0));
            }
            UiIcon::Check | UiIcon::Saved => {
                poly(&[(5.0, 12.5), (10.0, 17.5), (19.0, 7.0)]);
            }
            UiIcon::Warning => {
                poly(&[(12.0, 4.0), (21.0, 20.0), (3.0, 20.0), (12.0, 4.0)]);
                line((12.0, 9.0), (12.0, 14.5));
                dot(12.0, 17.0, 1.0);
            }
            UiIcon::Error => {
                ring(12.0, 12.0, 8.0);
                line((8.5, 8.5), (15.5, 15.5));
                line((15.5, 8.5), (8.5, 15.5));
            }
            UiIcon::More => {
                for x in [6.0, 12.0, 18.0] {
                    dot(x, 12.0, 1.5);
                }
            }
            UiIcon::Language => {
                ring(12.0, 12.0, 8.0);
                line((4.0, 12.0), (20.0, 12.0));
                painter.add(egui::Shape::ellipse_stroke(p(12.0, 12.0), egui::vec2(side * 4.0 / 24.0, side * 8.0 / 24.0), stroke));
                line((6.0, 7.5), (18.0, 7.5));
                line((6.0, 16.5), (18.0, 16.5));
            }
            UiIcon::Modified => {
                dot(12.0, 12.0, 4.0);
            }
            UiIcon::AutoSave => {
                ring(12.0, 12.0, 7.0);
                poly(&[(12.0, 5.0), (12.0, 12.0), (16.5, 14.5)]);
                line((16.0, 5.5), (19.5, 7.5));
            }
            UiIcon::Search => magnifier(10.0, 10.0),
            UiIcon::Refresh => {
                ring(12.0, 12.0, 7.5);
                poly(&[(17.0, 6.0), (19.5, 9.5), (15.5, 10.0)]);
            }
            UiIcon::Pin => {
                poly(&[(8.0, 4.0), (16.0, 4.0), (14.5, 10.0), (18.0, 12.0), (6.0, 12.0), (9.5, 10.0), (8.0, 4.0)]);
                line((12.0, 12.0), (12.0, 20.0));
            }
            UiIcon::Window => {
                outline(4.0, 5.0, 13.0, 12.0);
                outline(8.0, 8.0, 12.0, 11.0);
                line((8.0, 12.0), (20.0, 12.0));
            }
            UiIcon::ThemeLight => {
                ring(12.0, 12.0, 4.0);
                for (dx, dy) in [(0.0, -8.0), (0.0, 8.0), (-8.0, 0.0), (8.0, 0.0), (5.7, 5.7), (5.7, -5.7), (-5.7, 5.7), (-5.7, -5.7)] {
                    line((12.0 + dx * 0.75, 12.0 + dy * 0.75), (12.0 + dx, 12.0 + dy));
                }
            }
            UiIcon::ThemeDark => {
                arc(12.0, 12.0, 7.5, 7.5, 0.7, 5.6);
                line((15.0, 4.5), (19.0, 8.5));
            }
            UiIcon::ThemeSystem => {
                outline(3.5, 5.0, 17.0, 11.0);
                line((12.0, 16.0), (12.0, 20.0));
                line((8.0, 20.0), (16.0, 20.0));
            }
            UiIcon::Home => {
                poly(&[(3.5, 11.5), (12.0, 4.0), (20.5, 11.5)]);
                poly(&[(6.0, 10.0), (6.0, 20.0), (18.0, 20.0), (18.0, 10.0)]);
                outline(10.0, 14.0, 4.0, 6.0);
            }
            UiIcon::ExportPdf => {
                page(5.0, 3.5, 14.0, 17.0);
                arrow_right(10.0, 12.5, 8.0);
            }
            UiIcon::Edit => {
                poly(&[(5.0, 19.0), (8.0, 18.0), (19.0, 7.0), (16.0, 4.0), (5.0, 15.0), (5.0, 19.0)]);
                line((14.0, 6.0), (17.0, 9.0));
            }
            UiIcon::Filter => {
                poly(&[(4.0, 5.0), (20.0, 5.0), (14.0, 12.0), (14.0, 19.0), (10.0, 17.0), (10.0, 12.0), (4.0, 5.0)]);
            }
            UiIcon::Play => {
                poly(&[(8.0, 5.0), (19.0, 12.0), (8.0, 19.0), (8.0, 5.0)]);
            }
            UiIcon::Pause => {
                line((9.0, 5.0), (9.0, 19.0));
                line((15.0, 5.0), (15.0, 19.0));
            }
            UiIcon::ChevronDown => {
                poly(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)]);
            }
            UiIcon::ChevronUp => {
                poly(&[(6.0, 15.0), (12.0, 9.0), (18.0, 15.0)]);
            }
        }
    }
}

pub(crate) fn spec(icon: UiIcon) -> IconSpec<'static> {
    IconSpec::glyph(&GLYPHS[icon as usize])
}

pub(crate) fn for_command(id: CommandId) -> UiIcon {
    use CommandId::*;
    match id {
        Save => UiIcon::Save,
        SaveAs => UiIcon::SaveAs,
        Undo => UiIcon::Undo,
        Redo => UiIcon::Redo,
        Cut => UiIcon::Cut,
        Copy => UiIcon::Copy,
        Paste => UiIcon::Paste,
        SelectAll => UiIcon::SelectAll,
        Bold => UiIcon::Bold,
        Italic => UiIcon::Italic,
        Underline => UiIcon::Underline,
        Strikeout => UiIcon::Strikeout,
        GrowFont => UiIcon::GrowFont,
        ShrinkFont => UiIcon::ShrinkFont,
        FontFamily => UiIcon::FontFamily,
        FontColor => UiIcon::FontColor,
        Highlight => UiIcon::Highlight,
        AlignLeft => UiIcon::AlignLeft,
        AlignCenter => UiIcon::AlignCenter,
        AlignRight => UiIcon::AlignRight,
        AlignJustify => UiIcon::AlignJustify,
        Bullet => UiIcon::Bullet,
        Numbering => UiIcon::Numbering,
        IndentIncrease => UiIcon::IndentIncrease,
        IndentDecrease => UiIcon::IndentDecrease,
        HangingIndent => UiIcon::HangingIndent,
        FirstLineIndent | RightIndent => UiIcon::HangingIndent,
        ParagraphSpacingIncrease => UiIcon::SpacingIncrease,
        ParagraphSpacingDecrease => UiIcon::SpacingDecrease,
        ParagraphStyle => UiIcon::ParagraphStyle,
        LineSpacing => UiIcon::LineSpacing,
        SubScript => UiIcon::SubScript,
        SuperScript => UiIcon::SuperScript,
        ClearFormatting => UiIcon::ClearFormatting,
        FormattingMarks => UiIcon::FormattingMarks,
        FormatPainter => UiIcon::FormatPainter,
        FontSize => UiIcon::FontSize,
        ZoomOut => UiIcon::ZoomOut,
        ZoomIn => UiIcon::ZoomIn,
        ZoomReset => UiIcon::ZoomReset,
        ZoomPageWidth => UiIcon::ZoomPageWidth,
        ZoomPage => UiIcon::ZoomPage,
        DiscardDraft => UiIcon::DiscardDraft,
        Find => UiIcon::Find,
        Replace => UiIcon::Replace,
        NewBlank => UiIcon::NewBlank,
        PrintPreview => UiIcon::PrintPreview,
        ToggleNavPane => UiIcon::NavPane,
        ToggleStylesPane => UiIcon::StylesPane,
        ReadMode => UiIcon::ReadMode,
        FocusMode => UiIcon::FocusMode,
        OutlineView => UiIcon::OutlineView,
        DraftView => UiIcon::DraftView,
        WebLayout => UiIcon::WebLayout,
        SideBySideView => UiIcon::SideBySide,
        SplitView => UiIcon::SplitView,
        VerticalRuler => UiIcon::VerticalRuler,
        PageGaps => UiIcon::PageGaps,
        GoToPage => UiIcon::GoToPage,
        WordCountDialog => UiIcon::WordCount,
        FontParagraphDialog => UiIcon::FontParagraph,
        InsertPagebreak => UiIcon::PageBreak,
        InsertTable => UiIcon::Table,
        InsertPicture => UiIcon::Picture,
        InsertLink => UiIcon::Link,
        InsertCoverPage => UiIcon::CoverPage,
        InsertBlankPage => UiIcon::BlankPage,
        PageMargins => UiIcon::PageMargins,
        OrientationLandscape => UiIcon::Landscape,
        OrientationPortrait => UiIcon::Portrait,
        PageSizeA4 | PageSizeLetter | PageSizeA5 | PageSizeLegal => UiIcon::PageSize,
        InsertToc => UiIcon::Toc,
        InsertFootnote => UiIcon::Footnote,
        ReviewComments => UiIcon::Comments,
        ReviewTrackChanges => UiIcon::TrackChanges,
        Spelling => UiIcon::Spelling,
        Ruler => UiIcon::Ruler,
        TableDesign => UiIcon::TableDesign,
        TableLayout => UiIcon::TableLayout,
        PictureFormat => UiIcon::PictureFormat,
    }
}

pub(crate) fn for_backstage(page: BackstagePage) -> UiIcon {
    match page {
        BackstagePage::Home => UiIcon::Home,
        BackstagePage::New => UiIcon::NewDocument,
        BackstagePage::Open => UiIcon::Open,
        BackstagePage::Recent => UiIcon::Recent,
        BackstagePage::Info => UiIcon::Info,
        BackstagePage::Save => UiIcon::Save,
        BackstagePage::SaveAs => UiIcon::SaveAs,
        BackstagePage::Print => UiIcon::Print,
        BackstagePage::ExportPdf => UiIcon::ExportPdf,
        BackstagePage::Options => UiIcon::Options,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::COMMAND_SPECS;
    use pho_ui::contract::MemoKey;

    #[test]
    fn icon_catalog_covers_commands_and_backstage_with_stable_keys() {
        for command_spec in COMMAND_SPECS {
            let icon = for_command(command_spec.id);
            let _ = spec(icon);
        }
        for page in crate::document::BackstagePage::ALL {
            let _ = spec(for_backstage(page));
        }
        assert_ne!(MemoKey::of(&UiIcon::Save), MemoKey::of(&UiIcon::Copy));
        assert_ne!(MemoKey::of(&UiIcon::ReadMode), MemoKey::of(&UiIcon::FocusMode));
        assert_eq!(MemoKey::of(&UiIcon::Save), MemoKey::of(&UiIcon::Save));
    }
}
