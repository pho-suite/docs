//! PHO Docs monochrome icon catalog. Generic MIT Fluent assets use the canonical (not
//! language-specific) pinned SVGs. Original PHO pictograms in `icons/pho` clarify the
//! word-processing commands without an appropriate generic icon. Both sets use the
//! current theme ink and state tokens; neither contains proprietary Word artwork.
//! Find/Search, BlankPage/File and Modified/Edit intentionally share familiar metaphors.

use std::borrow::Cow;

use pho_ui::primitives::{AppIcons, IconSpec, register_app_icons};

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
    Minimize,
    Maximize,
    Share,
    Dictate,
    AddIns,
    Editor,
    ChevronDown,
    ChevronUp,
    BoldFilled,
    ItalicFilled,
    UnderlineFilled,
    StrikeoutFilled,
    AlignLeftFilled,
    AlignCenterFilled,
    AlignRightFilled,
    AlignJustifyFilled,
    Account,
    Sensitivity,
    Borders,
    Shading,
    ChangeCase,
    TextEffects,
    MultilevelList,
    Sort,
    FirstLineIndent,
    RightIndent,
    Next,
    FocusExit,
}

const GLYPH_COUNT: usize = UiIcon::FocusExit as usize;
static GLYPHS: [UiIcon; GLYPH_COUNT] = [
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
    UiIcon::Minimize,
    UiIcon::Maximize,
    UiIcon::Share,
    UiIcon::Dictate,
    UiIcon::AddIns,
    UiIcon::Editor,
    UiIcon::ChevronDown,
    UiIcon::ChevronUp,
    UiIcon::BoldFilled,
    UiIcon::ItalicFilled,
    UiIcon::UnderlineFilled,
    UiIcon::StrikeoutFilled,
    UiIcon::AlignLeftFilled,
    UiIcon::AlignCenterFilled,
    UiIcon::AlignRightFilled,
    UiIcon::AlignJustifyFilled,
    UiIcon::Account,
    UiIcon::Sensitivity,
    UiIcon::Borders,
    UiIcon::Shading,
    UiIcon::ChangeCase,
    UiIcon::TextEffects,
    UiIcon::MultilevelList,
    UiIcon::Sort,
    UiIcon::FirstLineIndent,
    UiIcon::RightIndent,
    UiIcon::Next,
    UiIcon::FocusExit,
];

static ICON_FILES: &[(&str, &[u8])] = &[
    ("pho_save", include_bytes!("../icons/fluent/ic_fluent_save_24_regular.svg")),
    ("pho_save_as", include_bytes!("../icons/fluent/ic_fluent_save_copy_24_regular.svg")),
    ("pho_undo", include_bytes!("../icons/fluent/ic_fluent_arrow_undo_24_regular.svg")),
    ("pho_redo", include_bytes!("../icons/fluent/ic_fluent_arrow_redo_24_regular.svg")),
    ("pho_cut", include_bytes!("../icons/fluent/ic_fluent_cut_24_regular.svg")),
    ("pho_copy", include_bytes!("../icons/fluent/ic_fluent_copy_24_regular.svg")),
    ("pho_paste", include_bytes!("../icons/fluent/ic_fluent_clipboard_paste_24_regular.svg")),
    ("pho_select_all", include_bytes!("../icons/fluent/ic_fluent_cursor_24_regular.svg")),
    ("pho_bold", include_bytes!("../icons/fluent/ic_fluent_text_bold_24_regular.svg")),
    ("pho_italic", include_bytes!("../icons/fluent/ic_fluent_text_italic_24_regular.svg")),
    ("pho_underline", include_bytes!("../icons/fluent/ic_fluent_text_underline_24_regular.svg")),
    ("pho_strikeout", include_bytes!("../icons/fluent/ic_fluent_text_strikethrough_24_regular.svg")),
    ("pho_grow_font", include_bytes!("../icons/fluent/ic_fluent_font_increase_24_regular.svg")),
    ("pho_shrink_font", include_bytes!("../icons/fluent/ic_fluent_font_decrease_24_regular.svg")),
    ("pho_font_family", include_bytes!("../icons/fluent/ic_fluent_text_font_24_regular.svg")),
    ("pho_font_color", include_bytes!("../icons/fluent/ic_fluent_text_color_24_regular.svg")),
    ("pho_highlight", include_bytes!("../icons/fluent/ic_fluent_highlight_24_regular.svg")),
    ("pho_align_left", include_bytes!("../icons/fluent/ic_fluent_text_align_left_24_regular.svg")),
    ("pho_align_center", include_bytes!("../icons/fluent/ic_fluent_text_align_center_24_regular.svg")),
    ("pho_align_right", include_bytes!("../icons/fluent/ic_fluent_text_align_right_24_regular.svg")),
    ("pho_align_justify", include_bytes!("../icons/fluent/ic_fluent_text_align_justify_24_regular.svg")),
    ("pho_bullet", include_bytes!("../icons/fluent/ic_fluent_text_bullet_list_24_regular.svg")),
    ("pho_numbering", include_bytes!("../icons/fluent/ic_fluent_text_number_list_ltr_24_regular.svg")),
    ("pho_indent_increase", include_bytes!("../icons/fluent/ic_fluent_text_indent_increase_24_regular.svg")),
    ("pho_indent_decrease", include_bytes!("../icons/fluent/ic_fluent_text_indent_decrease_24_regular.svg")),
    ("pho_hanging_indent", include_bytes!("../icons/pho/hanging_indent.svg")),
    ("pho_spacing_increase", include_bytes!("../icons/fluent/ic_fluent_text_add_space_before_24_regular.svg")),
    ("pho_spacing_decrease", include_bytes!("../icons/fluent/ic_fluent_text_add_space_after_24_regular.svg")),
    ("pho_paragraph_style", include_bytes!("../icons/fluent/ic_fluent_text_edit_style_24_regular.svg")),
    ("pho_line_spacing", include_bytes!("../icons/fluent/ic_fluent_text_line_spacing_24_regular.svg")),
    ("pho_sub_script", include_bytes!("../icons/fluent/ic_fluent_text_subscript_24_regular.svg")),
    ("pho_super_script", include_bytes!("../icons/fluent/ic_fluent_text_superscript_24_regular.svg")),
    ("pho_clear_formatting", include_bytes!("../icons/fluent/ic_fluent_text_clear_formatting_24_regular.svg")),
    ("pho_formatting_marks", include_bytes!("../icons/fluent/ic_fluent_text_paragraph_24_regular.svg")),
    ("pho_format_painter", include_bytes!("../icons/fluent/ic_fluent_clipboard_brush_24_regular.svg")),
    ("pho_font_size", include_bytes!("../icons/fluent/ic_fluent_text_font_size_24_regular.svg")),
    ("pho_zoom_out", include_bytes!("../icons/fluent/ic_fluent_zoom_out_24_regular.svg")),
    ("pho_zoom_in", include_bytes!("../icons/fluent/ic_fluent_zoom_in_24_regular.svg")),
    ("pho_zoom_reset", include_bytes!("../icons/fluent/ic_fluent_document_100_24_regular.svg")),
    ("pho_zoom_page_width", include_bytes!("../icons/fluent/ic_fluent_arrow_autofit_width_24_regular.svg")),
    ("pho_zoom_page", include_bytes!("../icons/fluent/ic_fluent_page_fit_24_regular.svg")),
    ("pho_discard_draft", include_bytes!("../icons/fluent/ic_fluent_delete_24_regular.svg")),
    ("pho_find", include_bytes!("../icons/fluent/ic_fluent_search_24_regular.svg")),
    ("pho_replace", include_bytes!("../icons/fluent/ic_fluent_text_replace_24_regular.svg")),
    ("pho_new_blank", include_bytes!("../icons/fluent/ic_fluent_document_add_24_regular.svg")),
    ("pho_print_preview", include_bytes!("../icons/fluent/ic_fluent_document_border_print_24_regular.svg")),
    ("pho_nav_pane", include_bytes!("../icons/fluent/ic_fluent_panel_left_24_regular.svg")),
    ("pho_styles_pane", include_bytes!("../icons/fluent/ic_fluent_panel_right_24_regular.svg")),
    ("pho_read_mode", include_bytes!("../icons/fluent/ic_fluent_book_open_24_regular.svg")),
    ("pho_focus_mode", include_bytes!("../icons/fluent/ic_fluent_eye_tracking_24_regular.svg")),
    ("pho_outline_view", include_bytes!("../icons/fluent/ic_fluent_document_bullet_list_24_regular.svg")),
    ("pho_draft_view", include_bytes!("../icons/fluent/ic_fluent_drafts_24_regular.svg")),
    ("pho_web_layout", include_bytes!("../icons/fluent/ic_fluent_globe_24_regular.svg")),
    ("pho_side_by_side", include_bytes!("../icons/fluent/ic_fluent_dual_screen_24_regular.svg")),
    ("pho_split_view", include_bytes!("../icons/fluent/ic_fluent_split_horizontal_24_regular.svg")),
    ("pho_vertical_ruler", include_bytes!("../icons/pho/vertical_ruler.svg")),
    ("pho_page_gaps", include_bytes!("../icons/pho/page_gaps.svg")),
    ("pho_go_to_page", include_bytes!("../icons/fluent/ic_fluent_document_arrow_right_24_regular.svg")),
    ("pho_word_count", include_bytes!("../icons/fluent/ic_fluent_text_word_count_24_regular.svg")),
    ("pho_font_paragraph", include_bytes!("../icons/fluent/ic_fluent_text_font_info_24_regular.svg")),
    ("pho_page_break", include_bytes!("../icons/fluent/ic_fluent_document_page_break_24_regular.svg")),
    ("pho_table", include_bytes!("../icons/fluent/ic_fluent_table_24_regular.svg")),
    ("pho_picture", include_bytes!("../icons/fluent/ic_fluent_image_24_regular.svg")),
    ("pho_link", include_bytes!("../icons/fluent/ic_fluent_link_24_regular.svg")),
    ("pho_cover_page", include_bytes!("../icons/fluent/ic_fluent_document_header_24_regular.svg")),
    ("pho_blank_page", include_bytes!("../icons/fluent/ic_fluent_document_24_regular.svg")),
    ("pho_page_margins", include_bytes!("../icons/fluent/ic_fluent_document_margins_24_regular.svg")),
    ("pho_landscape", include_bytes!("../icons/fluent/ic_fluent_document_landscape_24_regular.svg")),
    ("pho_portrait", include_bytes!("../icons/fluent/ic_fluent_orientation_portrait_24_regular.svg")),
    ("pho_page_size", include_bytes!("../icons/fluent/ic_fluent_document_width_24_regular.svg")),
    ("pho_toc", include_bytes!("../icons/fluent/ic_fluent_text_bullet_list_tree_24_regular.svg")),
    ("pho_footnote", include_bytes!("../icons/fluent/ic_fluent_text_footnote_24_regular.svg")),
    ("pho_comments", include_bytes!("../icons/fluent/ic_fluent_comment_24_regular.svg")),
    ("pho_track_changes", include_bytes!("../icons/fluent/ic_fluent_document_edit_24_regular.svg")),
    ("pho_spelling", include_bytes!("../icons/fluent/ic_fluent_text_grammar_checkmark_24_regular.svg")),
    ("pho_ruler", include_bytes!("../icons/fluent/ic_fluent_ruler_24_regular.svg")),
    ("pho_table_design", include_bytes!("../icons/fluent/ic_fluent_table_settings_24_regular.svg")),
    ("pho_table_layout", include_bytes!("../icons/fluent/ic_fluent_table_resize_column_24_regular.svg")),
    ("pho_picture_format", include_bytes!("../icons/fluent/ic_fluent_image_edit_24_regular.svg")),
    ("pho_back", include_bytes!("../icons/fluent/ic_fluent_arrow_left_24_regular.svg")),
    ("pho_file", include_bytes!("../icons/fluent/ic_fluent_document_24_regular.svg")),
    ("pho_open", include_bytes!("../icons/fluent/ic_fluent_folder_open_24_regular.svg")),
    ("pho_recent", include_bytes!("../icons/fluent/ic_fluent_history_24_regular.svg")),
    ("pho_info", include_bytes!("../icons/fluent/ic_fluent_info_24_regular.svg")),
    ("pho_options", include_bytes!("../icons/fluent/ic_fluent_options_24_regular.svg")),
    ("pho_close", include_bytes!("../icons/fluent/ic_fluent_dismiss_24_regular.svg")),
    ("pho_check", include_bytes!("../icons/fluent/ic_fluent_checkmark_24_regular.svg")),
    ("pho_warning", include_bytes!("../icons/fluent/ic_fluent_warning_24_regular.svg")),
    ("pho_error", include_bytes!("../icons/fluent/ic_fluent_error_circle_24_regular.svg")),
    ("pho_more", include_bytes!("../icons/fluent/ic_fluent_more_horizontal_24_regular.svg")),
    ("pho_language", include_bytes!("../icons/fluent/ic_fluent_local_language_24_regular.svg")),
    ("pho_saved", include_bytes!("../icons/fluent/ic_fluent_checkmark_circle_24_regular.svg")),
    ("pho_modified", include_bytes!("../icons/fluent/ic_fluent_edit_24_regular.svg")),
    ("pho_auto_save", include_bytes!("../icons/fluent/ic_fluent_save_sync_24_regular.svg")),
    ("pho_search", include_bytes!("../icons/fluent/ic_fluent_search_24_regular.svg")),
    ("pho_refresh", include_bytes!("../icons/fluent/ic_fluent_arrow_clockwise_24_regular.svg")),
    ("pho_pin", include_bytes!("../icons/fluent/ic_fluent_pin_24_regular.svg")),
    ("pho_window", include_bytes!("../icons/fluent/ic_fluent_window_24_regular.svg")),
    ("pho_theme_light", include_bytes!("../icons/fluent/ic_fluent_weather_sunny_24_regular.svg")),
    ("pho_theme_dark", include_bytes!("../icons/fluent/ic_fluent_weather_moon_24_regular.svg")),
    ("pho_theme_system", include_bytes!("../icons/fluent/ic_fluent_desktop_24_regular.svg")),
    ("pho_new_document", include_bytes!("../icons/fluent/ic_fluent_document_one_page_add_24_regular.svg")),
    ("pho_sample", include_bytes!("../icons/fluent/ic_fluent_document_copy_24_regular.svg")),
    ("pho_home", include_bytes!("../icons/fluent/ic_fluent_home_24_regular.svg")),
    ("pho_print", include_bytes!("../icons/fluent/ic_fluent_print_24_regular.svg")),
    ("pho_export_pdf", include_bytes!("../icons/fluent/ic_fluent_arrow_export_24_regular.svg")),
    ("pho_help", include_bytes!("../icons/fluent/ic_fluent_question_circle_24_regular.svg")),
    ("pho_edit", include_bytes!("../icons/fluent/ic_fluent_edit_24_regular.svg")),
    ("pho_filter", include_bytes!("../icons/fluent/ic_fluent_filter_24_regular.svg")),
    ("pho_play", include_bytes!("../icons/fluent/ic_fluent_play_24_regular.svg")),
    ("pho_pause", include_bytes!("../icons/fluent/ic_fluent_pause_24_regular.svg")),
    ("pho_minimize", include_bytes!("../icons/fluent/ic_fluent_subtract_24_regular.svg")),
    ("pho_maximize", include_bytes!("../icons/fluent/ic_fluent_square_24_regular.svg")),
    ("pho_share", include_bytes!("../icons/fluent/ic_fluent_share_24_regular.svg")),
    ("pho_dictate", include_bytes!("../icons/fluent/ic_fluent_mic_24_regular.svg")),
    ("pho_add_ins", include_bytes!("../icons/fluent/ic_fluent_apps_add_in_24_regular.svg")),
    ("pho_editor", include_bytes!("../icons/fluent/ic_fluent_pen_sparkle_24_regular.svg")),
    ("pho_chevron_down", include_bytes!("../icons/fluent/ic_fluent_chevron_down_24_regular.svg")),
    ("pho_chevron_up", include_bytes!("../icons/fluent/ic_fluent_chevron_up_24_regular.svg")),
    ("pho_bold_filled", include_bytes!("../icons/fluent/ic_fluent_text_bold_24_filled.svg")),
    ("pho_italic_filled", include_bytes!("../icons/fluent/ic_fluent_text_italic_24_filled.svg")),
    ("pho_underline_filled", include_bytes!("../icons/fluent/ic_fluent_text_underline_24_filled.svg")),
    ("pho_strikeout_filled", include_bytes!("../icons/fluent/ic_fluent_text_strikethrough_24_filled.svg")),
    ("pho_align_left_filled", include_bytes!("../icons/fluent/ic_fluent_text_align_left_24_filled.svg")),
    ("pho_align_center_filled", include_bytes!("../icons/fluent/ic_fluent_text_align_center_24_filled.svg")),
    ("pho_align_right_filled", include_bytes!("../icons/fluent/ic_fluent_text_align_right_24_filled.svg")),
    ("pho_align_justify_filled", include_bytes!("../icons/fluent/ic_fluent_text_align_justify_24_filled.svg")),
    ("pho_account", include_bytes!("../icons/fluent/ic_fluent_person_24_regular.svg")),
    ("pho_sensitivity", include_bytes!("../icons/fluent/ic_fluent_shield_24_regular.svg")),
    ("pho_borders", include_bytes!("../icons/fluent/ic_fluent_border_all_24_regular.svg")),
    ("pho_shading", include_bytes!("../icons/fluent/ic_fluent_paint_bucket_24_regular.svg")),
    ("pho_change_case", include_bytes!("../icons/fluent/ic_fluent_text_change_case_24_regular.svg")),
    ("pho_text_effects", include_bytes!("../icons/fluent/ic_fluent_text_effects_24_regular.svg")),
    ("pho_multilevel_list", include_bytes!("../icons/pho/multilevel_list.svg")),
    ("pho_sort", include_bytes!("../icons/fluent/ic_fluent_text_sort_ascending_24_regular.svg")),
    ("pho_first_line_indent", include_bytes!("../icons/pho/first_line_indent.svg")),
    ("pho_right_indent", include_bytes!("../icons/fluent/ic_fluent_text_indent_increase_rtl_24_regular.svg")),
    ("pho_next", include_bytes!("../icons/fluent/ic_fluent_arrow_right_24_regular.svg")),
    ("pho_focus_exit", include_bytes!("../icons/fluent/ic_fluent_full_screen_minimize_24_regular.svg")),
];

static DOCS_ICONS: AppIcons = AppIcons::new("pho-docs-icons", None, ICON_FILES);

/// Original PHO Docs brand artwork (PHO Suite logo set, unmodified source file). The runtime copy
/// adds only the craft-ui `fixed` layer class so the renderer preserves the supplied colours.
const PHO_DOCS_BRAND_SVG: &[u8] = include_bytes!("../../../assets/brand/pho-docs.svg");
const PHO_DOCS_BRAND_ICON: &str = "pho_brand_logo";
static BRAND_ICONS: std::sync::OnceLock<&'static AppIcons> = std::sync::OnceLock::new();

fn brand_icons() -> &'static AppIcons {
    BRAND_ICONS.get_or_init(|| {
        let fixed = match std::str::from_utf8(PHO_DOCS_BRAND_SVG) {
            Ok(text) => text.replacen("<svg ", "<svg class=\"fixed\" ", 1).into_bytes(),
            Err(_) => PHO_DOCS_BRAND_SVG.to_vec(),
        };
        let fixed: &'static [u8] = Box::leak(fixed.into_boxed_slice());
        let entries: &'static [(&'static str, &'static [u8])] = Box::leak(Box::new([(PHO_DOCS_BRAND_ICON, fixed)]));
        Box::leak(Box::new(AppIcons::new("pho-docs-brand", None, entries)))
    })
}

pub(crate) fn install() {
    register_app_icons(&DOCS_ICONS);
    register_app_icons(brand_icons());
}

pub(crate) fn spec(icon: UiIcon) -> IconSpec<'static> {
    if icon == UiIcon::AppMark {
        let id = Cow::Borrowed(PHO_DOCS_BRAND_ICON).into();
        return IconSpec::svg(id);
    }
    debug_assert_eq!(GLYPHS[icon as usize - 1], icon);
    let name = ICON_FILES[icon as usize - 1].0;
    let id = Cow::Borrowed(name).into();
    IconSpec::svg(id)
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
        FirstLineIndent => UiIcon::FirstLineIndent,
        RightIndent => UiIcon::RightIndent,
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
        ZoomDialog => UiIcon::Search,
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
        FontDialog => UiIcon::FontParagraph,
        ParagraphDialog => UiIcon::ParagraphStyle,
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
        DrawInk => UiIcon::Edit,
        DesignTheme => UiIcon::ThemeLight,
        MailingsStart => UiIcon::File,
        HelpSupport => UiIcon::Help,
        Borders => UiIcon::Borders,
        Shading => UiIcon::Shading,
        ChangeCase => UiIcon::ChangeCase,
        TextEffects => UiIcon::TextEffects,
        MultilevelList => UiIcon::MultilevelList,
        Sort => UiIcon::Sort,
    }
}

/// Filled variants for active toggle controls (Word-style pressed state); plain mapping otherwise.
pub(crate) fn for_command_active(id: CommandId, active: bool) -> UiIcon {
    if active {
        match id {
            CommandId::Bold => return UiIcon::BoldFilled,
            CommandId::Italic => return UiIcon::ItalicFilled,
            CommandId::Underline => return UiIcon::UnderlineFilled,
            CommandId::Strikeout => return UiIcon::StrikeoutFilled,
            CommandId::AlignLeft => return UiIcon::AlignLeftFilled,
            CommandId::AlignCenter => return UiIcon::AlignCenterFilled,
            CommandId::AlignRight => return UiIcon::AlignRightFilled,
            CommandId::AlignJustify => return UiIcon::AlignJustifyFilled,
            _ => {}
        }
    }
    for_command(id)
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

    #[test]
    fn icon_catalog_covers_commands_and_backstage() {
        install();
        assert_eq!(GLYPHS.len(), GLYPH_COUNT);
        assert_eq!(ICON_FILES.len(), GLYPH_COUNT);
        assert_eq!(UiIcon::FocusExit as usize, GLYPH_COUNT);
        for command_spec in COMMAND_SPECS {
            let _ = spec(for_command(command_spec.id));
        }
        for page in crate::document::BackstagePage::ALL {
            let _ = spec(for_backstage(page));
        }
        let mut names = std::collections::HashSet::new();
        for (glyph, (name, bytes)) in GLYPHS.into_iter().zip(ICON_FILES) {
            assert!(names.insert(name), "duplicate registered name for {glyph:?}");
            let icon = spec(glyph);
            let pho_ui::primitives::IconSource::Svg(id) = &icon.source else { panic!("missing SVG source for {glyph:?}") };
            assert!(pho_ui::primitives::has_icon(id), "unregistered glyph {glyph:?}");
            let tree = pho_ui::primitives::svg_tree::parse(bytes).unwrap_or_else(|error| panic!("{glyph:?}: {error}"));
            assert!(!tree.root().children().is_empty(), "empty rendered tree for {glyph:?}");
            assert_eq!(tree.size().width(), 24.0, "{glyph:?}");
            assert_eq!(tree.size().height(), 24.0, "{glyph:?}");
        }
        for (a, b) in [
            (CommandId::HangingIndent, CommandId::FirstLineIndent),
            (CommandId::FirstLineIndent, CommandId::RightIndent),
            (CommandId::ParagraphSpacingIncrease, CommandId::ParagraphSpacingDecrease),
            (CommandId::MultilevelList, CommandId::OutlineView),
            (CommandId::ZoomReset, CommandId::ZoomPage),
        ] {
            let a = for_command(a);
            let b = for_command(b);
            assert_ne!(a, b);
            assert_ne!(ICON_FILES[a as usize - 1].1, ICON_FILES[b as usize - 1].1);
        }
        assert!(spec(UiIcon::Save) != spec(UiIcon::Copy));
        assert!(spec(UiIcon::Minimize) != spec(UiIcon::Maximize));
        assert_eq!(for_command_active(CommandId::Bold, true), UiIcon::BoldFilled);
        assert_eq!(for_command_active(CommandId::Bold, false), UiIcon::Bold);
        assert!(spec(UiIcon::Bold) != spec(UiIcon::BoldFilled));
        assert!(spec(UiIcon::AppMark) != spec(UiIcon::Account));
    }

    #[test]
    fn every_ribbon_and_status_icon_has_a_nonempty_monochrome_asset() {
        use crate::commands::RIBBON_GROUPS;
        let nonempty = |icon: UiIcon| {
            if icon == UiIcon::AppMark {
                assert!(!PHO_DOCS_BRAND_SVG.is_empty());
            } else {
                let index = icon as usize - 1;
                assert_eq!(GLYPHS[index], icon);
                assert!(!ICON_FILES[index].1.is_empty(), "empty icon asset for {icon:?}");
            }
            let _ = spec(icon);
        };
        for group in RIBBON_GROUPS {
            for &id in group.commands {
                let _ = crate::commands::command_spec(id);
                nonempty(for_command(id));
                nonempty(for_command_active(id, false));
                nonempty(for_command_active(id, true));
            }
        }
        for icon in [
            UiIcon::Spelling,
            UiIcon::Search,
            UiIcon::Language,
            UiIcon::AutoSave,
            UiIcon::Saved,
            UiIcon::Modified,
            UiIcon::ZoomOut,
            UiIcon::ZoomIn,
            UiIcon::ZoomReset,
            UiIcon::ZoomPageWidth,
            UiIcon::ZoomPage,
            UiIcon::WebLayout,
            UiIcon::PrintPreview,
            UiIcon::ReadMode,
            UiIcon::FocusMode,
            UiIcon::DraftView,
            UiIcon::More,
            UiIcon::Account,
        ] {
            nonempty(icon);
        }
        for filled in [UiIcon::BoldFilled, UiIcon::ItalicFilled, UiIcon::UnderlineFilled, UiIcon::StrikeoutFilled] {
            nonempty(filled);
        }
    }
}
