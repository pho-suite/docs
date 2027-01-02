//! Clean-room command registry: tab -> group -> command metadata, truthful availability
//! (implemented vs planned disabled commands), shortcuts and contextual tab hooks.

use egui::{Key, Modifiers};

use crate::i18n;

use crate::document::{ClipboardSelectionVisual, DocumentWindow, RibbonTab};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandId {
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
    FirstLineIndent,
    RightIndent,
    ParagraphSpacingIncrease,
    ParagraphSpacingDecrease,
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
    ToggleNavPane,
    ToggleStylesPane,
    ReadMode,
    FocusMode,
    OutlineView,
    DraftView,
    WebLayout,
    SideBySideView,
    SplitView,
    VerticalRuler,
    PageGaps,
    GoToPage,
    WordCountDialog,
    FontDialog,
    ParagraphDialog,
    InsertPagebreak,
    // Planned commands: surfaced disabled with a truthful reason (never fake working state).
    InsertTable,
    InsertPicture,
    InsertLink,
    InsertCoverPage,
    InsertBlankPage,
    PageMargins,
    OrientationLandscape,
    OrientationPortrait,
    PageSizeA4,
    PageSizeLetter,
    PageSizeA5,
    PageSizeLegal,
    InsertToc,
    InsertFootnote,
    ReviewComments,
    ReviewTrackChanges,
    Spelling,
    Ruler,
    TableDesign,
    TableLayout,
    PictureFormat,
    DrawInk,
    DesignTheme,
    MailingsStart,
    HelpSupport,
    Borders,
    Shading,
    ChangeCase,
    TextEffects,
    MultilevelList,
    Sort,
    ZoomDialog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shortcut {
    pub(crate) key: Key,
    pub(crate) ctrl: bool,
    pub(crate) shift: bool,
}

impl Shortcut {
    fn modifiers(self) -> Modifiers {
        let mut modifiers = Modifiers::NONE;
        if self.ctrl {
            modifiers |= Modifiers::COMMAND;
        }
        if self.shift {
            modifiers |= Modifiers::SHIFT;
        }
        modifiers
    }

    #[cfg(test)]
    fn matches(self, key: Key, modifiers: Modifiers) -> bool {
        self.key == key && self.ctrl == (modifiers.command || modifiers.ctrl) && self.shift == modifiers.shift && !modifiers.alt
    }

    pub(crate) fn label(self) -> String {
        let mut label = String::new();
        if self.ctrl {
            label.push_str("Ctrl+");
        }
        if self.shift {
            label.push_str("Shift+");
        }
        label.push_str(match self.key {
            Key::S => "S",
            Key::C => "C",
            Key::X => "X",
            Key::A => "A",
            Key::Z => "Z",
            Key::Y => "Y",
            Key::B => "B",
            Key::I => "I",
            Key::U => "U",
            Key::F => "F",
            Key::H => "H",
            Key::N => "N",
            Key::P => "P",
            _ => "",
        });
        label
    }
}

const CTRL_S: Shortcut = Shortcut { key: Key::S, ctrl: true, shift: false };
const CTRL_SHIFT_S: Shortcut = Shortcut { key: Key::S, ctrl: true, shift: true };
const CTRL_C: Shortcut = Shortcut { key: Key::C, ctrl: true, shift: false };
const CTRL_X: Shortcut = Shortcut { key: Key::X, ctrl: true, shift: false };
const CTRL_A: Shortcut = Shortcut { key: Key::A, ctrl: true, shift: false };
const CTRL_Z: Shortcut = Shortcut { key: Key::Z, ctrl: true, shift: false };
const CTRL_SHIFT_Z: Shortcut = Shortcut { key: Key::Z, ctrl: true, shift: true };
const CTRL_Y: Shortcut = Shortcut { key: Key::Y, ctrl: true, shift: false };
const CTRL_B: Shortcut = Shortcut { key: Key::B, ctrl: true, shift: false };
const CTRL_I: Shortcut = Shortcut { key: Key::I, ctrl: true, shift: false };
const CTRL_U: Shortcut = Shortcut { key: Key::U, ctrl: true, shift: false };
const CTRL_F: Shortcut = Shortcut { key: Key::F, ctrl: true, shift: false };
const CTRL_H: Shortcut = Shortcut { key: Key::H, ctrl: true, shift: false };
const CTRL_N: Shortcut = Shortcut { key: Key::N, ctrl: true, shift: false };
const CTRL_P: Shortcut = Shortcut { key: Key::P, ctrl: true, shift: false };

const NO_SHORTCUTS: &[Shortcut] = &[];
const SAVE_SHORTCUTS: &[Shortcut] = &[CTRL_S];
const SAVE_AS_SHORTCUTS: &[Shortcut] = &[CTRL_SHIFT_S];
const REDO_SHORTCUTS: &[Shortcut] = &[CTRL_Y, CTRL_SHIFT_Z];

pub(crate) struct CommandSpec {
    pub(crate) id: CommandId,
    pub(crate) label: &'static str,
    pub(crate) shortcuts: &'static [Shortcut],
    pub(crate) implemented: bool,
    pub(crate) requires_core: bool,
}

pub(crate) const COMMAND_SPECS: &[CommandSpec] = &[
    CommandSpec { id: CommandId::Save, label: "Save", shortcuts: SAVE_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::SaveAs, label: "Save As", shortcuts: SAVE_AS_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Undo, label: "Undo", shortcuts: &[CTRL_Z], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Redo, label: "Redo", shortcuts: REDO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Cut, label: "Cut", shortcuts: &[CTRL_X], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Copy, label: "Copy", shortcuts: &[CTRL_C], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Paste, label: "Paste", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::SelectAll, label: "Select All", shortcuts: &[CTRL_A], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Bold, label: "Bold", shortcuts: &[CTRL_B], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Italic, label: "Italic", shortcuts: &[CTRL_I], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Underline, label: "Underline", shortcuts: &[CTRL_U], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Strikeout, label: "Strikethrough", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::GrowFont, label: "Increase font size", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::ShrinkFont, label: "Decrease font size", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::FontFamily, label: "Font", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::FontColor, label: "Text colour", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Highlight, label: "Highlight", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::AlignLeft, label: "Left", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::AlignCenter, label: "Center", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::AlignRight, label: "Right", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::AlignJustify, label: "Justify", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Bullet, label: "Bullets", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Numbering, label: "Numbering", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::IndentIncrease, label: "Increase Indent", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::IndentDecrease, label: "Decrease Indent", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::HangingIndent, label: "Hanging Indent", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::FirstLineIndent, label: "First line indent", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::RightIndent, label: "Right indent", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec {
        id: CommandId::ParagraphSpacingIncrease,
        label: "Increase paragraph spacing",
        shortcuts: NO_SHORTCUTS,
        implemented: true,
        requires_core: true,
    },
    CommandSpec {
        id: CommandId::ParagraphSpacingDecrease,
        label: "Decrease paragraph spacing",
        shortcuts: NO_SHORTCUTS,
        implemented: true,
        requires_core: true,
    },
    CommandSpec { id: CommandId::ParagraphStyle, label: "Styles", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::LineSpacing, label: "Line spacing", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::SubScript, label: "Subscript", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::SuperScript, label: "Superscript", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::ClearFormatting, label: "Clear formatting", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::FormattingMarks, label: "Formatting marks", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::FormatPainter, label: "Format Painter", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::FontSize, label: "Font size", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::ZoomOut, label: "Zoom out", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::ZoomIn, label: "Zoom in", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::ZoomReset, label: "Reset zoom", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::ZoomDialog, label: "Zoom", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::ZoomPageWidth, label: "Page Width", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::ZoomPage, label: "Fit Page", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::DiscardDraft, label: "Discard recovery draft", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Find, label: "Find", shortcuts: &[CTRL_F], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::Replace, label: "Replace", shortcuts: &[CTRL_H], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::NewBlank, label: "Blank document", shortcuts: &[CTRL_N], implemented: true, requires_core: false },
    CommandSpec { id: CommandId::PrintPreview, label: "Print preview", shortcuts: &[CTRL_P], implemented: true, requires_core: true },
    CommandSpec { id: CommandId::ToggleNavPane, label: "Navigation Pane", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::ToggleStylesPane, label: "Styles Pane", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::ReadMode, label: "Read Mode", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::FocusMode, label: "Focus", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::OutlineView, label: "Outline View", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::DraftView, label: "Draft View", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::WebLayout, label: "Web Layout", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: false },
    CommandSpec { id: CommandId::SideBySideView, label: "Side-by-Side", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: false },
    CommandSpec { id: CommandId::SplitView, label: "Split", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: false },
    CommandSpec { id: CommandId::VerticalRuler, label: "Vertical Ruler", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::PageGaps, label: "Page Gaps", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::GoToPage, label: "Go To Page", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::WordCountDialog, label: "Word Count", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::FontDialog, label: "Font Dialog…", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::ParagraphDialog, label: "Paragraph Dialog…", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::InsertPagebreak, label: "Page Break", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::InsertTable, label: "Table", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::InsertPicture, label: "Picture", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::InsertLink, label: "Link", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::InsertCoverPage, label: "Cover Page", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::InsertBlankPage, label: "Blank Page", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::PageMargins, label: "Margins", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::OrientationLandscape, label: "Landscape", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::OrientationPortrait, label: "Portrait", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::PageSizeA4, label: "A4", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::PageSizeLetter, label: "Letter", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::PageSizeA5, label: "A5", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::PageSizeLegal, label: "Legal", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: true },
    CommandSpec { id: CommandId::InsertToc, label: "Table of Contents", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::InsertFootnote, label: "Footnote", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::ReviewComments, label: "Comments", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::ReviewTrackChanges, label: "Track Changes", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::Spelling, label: "Spelling", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::Ruler, label: "Ruler", shortcuts: NO_SHORTCUTS, implemented: true, requires_core: false },
    CommandSpec { id: CommandId::TableDesign, label: "Table Design", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::TableLayout, label: "Table Layout", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::PictureFormat, label: "Picture Format", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::DrawInk, label: "Ink", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: false },
    CommandSpec { id: CommandId::DesignTheme, label: "Designer", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: false },
    CommandSpec { id: CommandId::MailingsStart, label: "Start Mail Merge", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: false },
    CommandSpec { id: CommandId::HelpSupport, label: "Help", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: false },
    CommandSpec { id: CommandId::Borders, label: "Borders", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::Shading, label: "Shading", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::ChangeCase, label: "Change Case", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::TextEffects, label: "Text Effects", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::MultilevelList, label: "Multilevel List", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
    CommandSpec { id: CommandId::Sort, label: "Sort", shortcuts: NO_SHORTCUTS, implemented: false, requires_core: true },
];

pub(crate) fn command_key(id: CommandId) -> String {
    format!("{id:?}")
}

pub(crate) fn command_from_key(key: &str) -> Option<CommandId> {
    // Legacy persisted QAT key from before Font/Paragraph dialogs were split.
    if key == "FontParagraphDialog" {
        return Some(CommandId::FontDialog);
    }
    COMMAND_SPECS.iter().find(|spec| format!("{:?}", spec.id) == key).map(|spec| spec.id)
}

pub(crate) fn command_spec(id: CommandId) -> &'static CommandSpec {
    COMMAND_SPECS.iter().find(|spec| spec.id == id).unwrap_or_else(|| panic!("missing command spec for {id:?}"))
}
/// Commands the shell can actually execute as a single action (not just list/combo entries).
pub(crate) fn command_actionable(id: CommandId) -> bool {
    matches!(
        id,
        CommandId::Save
            | CommandId::SaveAs
            | CommandId::Undo
            | CommandId::Redo
            | CommandId::Cut
            | CommandId::Copy
            | CommandId::Paste
            | CommandId::SelectAll
            | CommandId::Bold
            | CommandId::Italic
            | CommandId::Underline
            | CommandId::Strikeout
            | CommandId::GrowFont
            | CommandId::ShrinkFont
            | CommandId::AlignLeft
            | CommandId::AlignCenter
            | CommandId::AlignRight
            | CommandId::AlignJustify
            | CommandId::Bullet
            | CommandId::Numbering
            | CommandId::IndentIncrease
            | CommandId::IndentDecrease
            | CommandId::HangingIndent
            | CommandId::ParagraphSpacingIncrease
            | CommandId::ParagraphSpacingDecrease
            | CommandId::SubScript
            | CommandId::SuperScript
            | CommandId::ClearFormatting
            | CommandId::FormattingMarks
            | CommandId::ZoomOut
            | CommandId::ZoomIn
            | CommandId::ZoomReset
            | CommandId::ZoomDialog
            | CommandId::ZoomPageWidth
            | CommandId::ZoomPage
            | CommandId::DiscardDraft
            | CommandId::Find
            | CommandId::Replace
            | CommandId::NewBlank
            | CommandId::PrintPreview
            | CommandId::ToggleNavPane
            | CommandId::ToggleStylesPane
            | CommandId::ReadMode
            | CommandId::FocusMode
            | CommandId::OutlineView
            | CommandId::DraftView
            | CommandId::VerticalRuler
            | CommandId::WordCountDialog
            | CommandId::FontDialog
            | CommandId::ParagraphDialog
            | CommandId::InsertPagebreak
            | CommandId::InsertTable
            | CommandId::InsertPicture
            | CommandId::OrientationLandscape
            | CommandId::OrientationPortrait
            | CommandId::PageSizeA4
            | CommandId::PageSizeLetter
            | CommandId::PageSizeA5
            | CommandId::PageSizeLegal
            | CommandId::Ruler
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CommandState {
    pub(crate) core_crashed: bool,
    pub(crate) zoom_dialog_available: bool,
    pub(crate) untitled: bool,
    pub(crate) has_recovery_draft: bool,
    pub(crate) clipboard_selection: ClipboardSelectionVisual,
    pub(crate) selection_context: SelectionContext,
}

impl CommandState {
    pub(crate) fn for_document(document: &DocumentWindow) -> Self {
        Self {
            core_crashed: document.core_crashed,
            zoom_dialog_available: !document.outline_view && !document.draft_view && !document.text_fallback,
            untitled: document.untitled_seed.is_some(),
            has_recovery_draft: document.recovery_draft_exists(),
            clipboard_selection: document.clipboard_selection,
            selection_context: document.selection_context,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Availability {
    Enabled,
    Disabled(&'static str),
}

pub(crate) fn command_availability(id: CommandId, state: CommandState) -> Availability {
    let spec = command_spec(id);
    if !spec.implemented {
        let reason = match id {
            CommandId::FontSize => {
                i18n::t("Absolute font size is disabled: pinned LibreOfficeKit's FontHeight command is a no-op (use Grow/Shrink).")
            }
            CommandId::FirstLineIndent | CommandId::RightIndent => {
                i18n::t("First-line and right indents are disabled: pinned LibreOfficeKit exposes no working non-interactive command.")
            }
            CommandId::InsertLink => i18n::t(
                "Hyperlink insertion is disabled: pinned LibreOfficeKit exposes only an interactive dialog, with no non-interactive insert schema.",
            ),
            CommandId::PageMargins => {
                i18n::t("Page margins are disabled: pinned LibreOfficeKit exposes margin controls only through an interactive dialog.")
            }
            CommandId::InsertCoverPage | CommandId::InsertBlankPage | CommandId::FormatPainter => {
                i18n::t("Disabled: pinned LibreOfficeKit exposes no working non-interactive command (P4c1 probe showed no document effect).")
            }
            CommandId::ReviewTrackChanges => i18n::t(
                "Track changes is disabled: pinned LibreOfficeKit's command only enables recording with no non-interactive disable (P4c1 probe).",
            ),
            CommandId::InsertToc => i18n::t(
                "Table of contents is disabled: pinned LibreOfficeKit's InsertTableOfContents command had no non-interactive document effect (P4c1 probe).",
            ),
            CommandId::InsertFootnote => i18n::t(
                "Footnote and endnote insertion is disabled: pinned LibreOfficeKit exposes interactive-dialog-only commands with no non-interactive schema (P4c1 probe).",
            ),
            CommandId::ReviewComments => {
                i18n::t("Comments are disabled: pinned LibreOfficeKit exposes no non-interactive comment insertion command (P4c1 probe).")
            }
            CommandId::Spelling => i18n::t(
                "Proofing is disabled: pinned LibreOfficeKit exposes no non-interactive spell/grammar engine command and this prototype uses no network proofing (P4c1 probe).",
            ),
            CommandId::WebLayout => i18n::t(
                "Web Layout is disabled: no distinct web-layout renderer is available in this prototype or pinned LibreOfficeKit; no fake web view is shown.",
            ),
            CommandId::SideBySideView => i18n::t(
                "Side-by-Side view is deferred to P5/P6: synchronized independent views of one document are not implemented and no half-baked split is shown.",
            ),
            CommandId::SplitView => i18n::t("Split view is deferred to P5/P6: independent synchronized panes for one document are not implemented."),
            CommandId::PageGaps => {
                i18n::t("Page Gaps is disabled: the pinned bridge has no verified configurable page-gap or multi-page layout control.")
            }
            CommandId::GoToPage => i18n::t(
                "Go To Page is disabled: pinned LibreOfficeKit's GoToPage command had no non-interactive document effect (P4c1 probe). Use Navigation > Pages for scroll-only viewing.",
            ),
            CommandId::DrawInk => i18n::t("Draw tools are out of scope for this local-first prototype; no drawing backend is wired."),
            CommandId::DesignTheme => i18n::t("Designer themes and templates are not implemented in this local-first prototype."),
            CommandId::MailingsStart => i18n::t("Mail Merge is out of scope for v1: no external data sources or cloud merge are used."),
            CommandId::HelpSupport => i18n::t("Offline help center is not implemented; no network support links are opened."),
            CommandId::Borders | CommandId::Shading => {
                i18n::t("Borders and shading are disabled: pinned LibreOfficeKit exposes no working non-interactive command (P4c1 probe).")
            }
            CommandId::ChangeCase => {
                i18n::t("Change Case is disabled: pinned LibreOfficeKit exposes no working non-interactive command in this prototype.")
            }
            CommandId::TextEffects => {
                i18n::t("Text Effects are disabled: pinned LibreOfficeKit exposes no working non-interactive command in this prototype.")
            }
            CommandId::MultilevelList => {
                i18n::t("Multilevel List is disabled: pinned LibreOfficeKit exposes no working non-interactive command in this prototype.")
            }
            CommandId::Sort => i18n::t("Sort is disabled: pinned LibreOfficeKit exposes no working non-interactive command in this prototype."),
            _ => i18n::t("This command is not implemented yet (planned for P4c3 or later)."),
        };
        return Availability::Disabled(reason);
    }
    if id == CommandId::ZoomDialog && !state.zoom_dialog_available {
        return Availability::Disabled(i18n::t("Open Print Layout to use the Zoom dialog."));
    }
    if spec.requires_core && state.core_crashed {
        return Availability::Disabled(i18n::t("The document core is stopped; close or reopen the document before using this command."));
    }
    if matches!(id, CommandId::Cut | CommandId::Copy) {
        let reason = match state.clipboard_selection {
            ClipboardSelectionVisual::Unknown => Some(i18n::t("Select text to copy or cut.")),
            ClipboardSelectionVisual::None => Some(i18n::t("No text is selected.")),
            ClipboardSelectionVisual::Graphic => {
                Some(i18n::t("Pictures and other non-text selections are not supported by the plain-text clipboard."))
            }
            ClipboardSelectionVisual::Text => None,
        };
        if let Some(reason) = reason {
            return Availability::Disabled(reason);
        }
    }
    if id == CommandId::DiscardDraft && !state.has_recovery_draft {
        return Availability::Disabled(i18n::t("No recovery draft to discard."));
    }
    let _ = state.untitled;
    Availability::Enabled
}

pub(crate) fn backstage_availability(page: crate::document::BackstagePage, state: CommandState) -> Availability {
    use crate::document::BackstagePage;
    match page {
        BackstagePage::Save | BackstagePage::SaveAs | BackstagePage::Print | BackstagePage::ExportPdf if state.core_crashed => {
            Availability::Disabled(i18n::t("The document core is stopped; close or reopen the document before using this command."))
        }
        _ => Availability::Enabled,
    }
}

pub(crate) fn command_tooltip(id: CommandId, state: CommandState) -> String {
    match command_availability(id, state) {
        Availability::Disabled(reason) => reason.to_owned(),
        Availability::Enabled => {
            let spec = command_spec(id);
            match spec.shortcuts.first() {
                Some(shortcut) => format!("{} ({})", i18n::t(spec.label), shortcut.label()),
                None => i18n::t(spec.label).to_owned(),
            }
        }
    }
}

pub(crate) const SHORTCUT_COMMANDS: &[CommandId] = &[
    CommandId::SaveAs,
    CommandId::Save,
    CommandId::Copy,
    CommandId::Cut,
    CommandId::SelectAll,
    CommandId::Undo,
    CommandId::Redo,
    CommandId::Bold,
    CommandId::Italic,
    CommandId::Underline,
    CommandId::NewBlank,
    CommandId::Find,
    CommandId::Replace,
    CommandId::PrintPreview,
];

#[cfg(test)]
pub(crate) fn command_for_shortcut(key: Key, modifiers: Modifiers) -> Option<CommandId> {
    SHORTCUT_COMMANDS.iter().copied().find(|id| command_spec(*id).shortcuts.iter().any(|shortcut| shortcut.matches(key, modifiers)))
}

pub(crate) fn consume_shortcut(input: &mut egui::InputState, id: CommandId) -> bool {
    command_spec(id).shortcuts.iter().any(|shortcut| input.consume_key(shortcut.modifiers(), shortcut.key))
}

#[cfg(test)]
pub(crate) fn shortcut_for(id: CommandId) -> Option<Shortcut> {
    command_spec(id).shortcuts.first().copied()
}

pub(crate) struct RibbonGroup {
    pub(crate) tab: RibbonTab,
    pub(crate) label: &'static str,
    pub(crate) commands: &'static [CommandId],
}

pub(crate) const RIBBON_GROUPS: &[RibbonGroup] = &[
    RibbonGroup {
        tab: RibbonTab::Home,
        label: "Clipboard",
        commands: &[CommandId::Paste, CommandId::Cut, CommandId::Copy, CommandId::FormatPainter],
    },
    RibbonGroup {
        tab: RibbonTab::Home,
        label: "Font",
        commands: &[
            CommandId::FontFamily,
            CommandId::FontSize,
            CommandId::GrowFont,
            CommandId::ShrinkFont,
            CommandId::ChangeCase,
            CommandId::Bold,
            CommandId::Italic,
            CommandId::Underline,
            CommandId::Strikeout,
            CommandId::SubScript,
            CommandId::SuperScript,
            CommandId::TextEffects,
            CommandId::Highlight,
            CommandId::FontColor,
            CommandId::ClearFormatting,
            CommandId::FontDialog,
        ],
    },
    RibbonGroup {
        tab: RibbonTab::Home,
        label: "Paragraph",
        commands: &[
            // Word's two-row reading order; the dialog is the actual group launcher.
            CommandId::Bullet,
            CommandId::Numbering,
            CommandId::MultilevelList,
            CommandId::IndentDecrease,
            CommandId::IndentIncrease,
            CommandId::Sort,
            CommandId::FormattingMarks,
            CommandId::AlignLeft,
            CommandId::AlignCenter,
            CommandId::AlignRight,
            CommandId::AlignJustify,
            CommandId::LineSpacing,
            CommandId::Shading,
            CommandId::Borders,
        ],
    },
    RibbonGroup { tab: RibbonTab::Home, label: "Styles", commands: &[CommandId::ParagraphStyle, CommandId::ToggleStylesPane] },
    RibbonGroup { tab: RibbonTab::Home, label: "Editing", commands: &[CommandId::Find, CommandId::Replace, CommandId::SelectAll] },
    RibbonGroup {
        tab: RibbonTab::Insert,
        label: "Pages",
        commands: &[CommandId::InsertCoverPage, CommandId::InsertBlankPage, CommandId::InsertPagebreak],
    },
    RibbonGroup { tab: RibbonTab::Insert, label: "Tables", commands: &[CommandId::InsertTable] },
    RibbonGroup { tab: RibbonTab::Insert, label: "Illustrations", commands: &[CommandId::InsertPicture] },
    RibbonGroup { tab: RibbonTab::Insert, label: "Links", commands: &[CommandId::InsertLink] },
    RibbonGroup {
        tab: RibbonTab::Layout,
        label: "Page Setup",
        commands: &[
            CommandId::PageMargins,
            CommandId::OrientationPortrait,
            CommandId::OrientationLandscape,
            CommandId::PageSizeA4,
            CommandId::PageSizeLetter,
            CommandId::PageSizeA5,
            CommandId::PageSizeLegal,
            CommandId::InsertPagebreak,
        ],
    },
    RibbonGroup { tab: RibbonTab::References, label: "References", commands: &[CommandId::InsertToc, CommandId::InsertFootnote] },
    RibbonGroup { tab: RibbonTab::Review, label: "Proofing", commands: &[CommandId::Spelling, CommandId::WordCountDialog] },
    RibbonGroup { tab: RibbonTab::Review, label: "Comments", commands: &[CommandId::ReviewComments] },
    RibbonGroup { tab: RibbonTab::Review, label: "Tracking", commands: &[CommandId::ReviewTrackChanges] },
    RibbonGroup {
        tab: RibbonTab::View,
        label: "Views",
        commands: &[CommandId::ReadMode, CommandId::WebLayout, CommandId::OutlineView, CommandId::DraftView],
    },
    RibbonGroup { tab: RibbonTab::View, label: "Immersive", commands: &[CommandId::FocusMode] },
    RibbonGroup {
        tab: RibbonTab::View,
        label: "Show",
        commands: &[CommandId::Ruler, CommandId::VerticalRuler, CommandId::ToggleNavPane, CommandId::ToggleStylesPane],
    },
    RibbonGroup {
        tab: RibbonTab::View,
        label: "Zoom",
        commands: &[
            CommandId::ZoomDialog,
            CommandId::ZoomReset,
            CommandId::ZoomPage,
            CommandId::ZoomPageWidth,
            CommandId::ZoomOut,
            CommandId::ZoomIn,
        ],
    },
    RibbonGroup { tab: RibbonTab::View, label: "Window", commands: &[CommandId::SideBySideView, CommandId::SplitView] },
    RibbonGroup { tab: RibbonTab::View, label: "Page Navigation", commands: &[CommandId::GoToPage, CommandId::PageGaps] },
    RibbonGroup { tab: RibbonTab::Draw, label: "Drawing", commands: &[CommandId::DrawInk] },
    RibbonGroup { tab: RibbonTab::Design, label: "Design", commands: &[CommandId::DesignTheme] },
    RibbonGroup { tab: RibbonTab::Mailings, label: "Mailings", commands: &[CommandId::MailingsStart] },
    RibbonGroup { tab: RibbonTab::Help, label: "Help", commands: &[CommandId::HelpSupport] },
];

pub(crate) fn ribbon_groups(tab: RibbonTab) -> impl Iterator<Item = &'static RibbonGroup> {
    RIBBON_GROUPS.iter().filter(move |group| group.tab == tab)
}

/// Case-insensitive command search across registry labels, localized labels and shortcut names.
pub(crate) fn search_commands(query: &str) -> Vec<CommandId> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    COMMAND_SPECS
        .iter()
        .filter(|spec| {
            let label = spec.label.to_lowercase();
            let localized = i18n::t(spec.label).to_lowercase();
            let shortcut = spec.shortcuts.iter().any(|shortcut| shortcut.label().to_lowercase().contains(&needle));
            let state = CommandState {
                core_crashed: false,
                zoom_dialog_available: true,
                untitled: false,
                has_recovery_draft: false,
                clipboard_selection: ClipboardSelectionVisual::Unknown,
                selection_context: SelectionContext::default(),
            };
            let reason = match command_availability(spec.id, state) {
                Availability::Disabled(reason) => reason.to_lowercase(),
                Availability::Enabled => String::new(),
            };
            label.contains(&needle) || localized.contains(&needle) || shortcut || reason.contains(&needle)
        })
        .map(|spec| spec.id)
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SelectionContext {
    pub(crate) table: bool,
    pub(crate) picture: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ContextualTab {
    pub(crate) id: &'static str,
    pub(crate) label: &'static str,
    pub(crate) commands: &'static [CommandId],
}

const TABLE_TABS: &[ContextualTab] = &[
    ContextualTab { id: "table-design", label: "Table Design", commands: &[CommandId::TableDesign] },
    ContextualTab { id: "table-layout", label: "Table Layout", commands: &[CommandId::TableLayout] },
];
const PICTURE_TABS: &[ContextualTab] = &[ContextualTab { id: "picture-format", label: "Picture Format", commands: &[CommandId::PictureFormat] }];

/// Contextual extension hook: object selection state decides which contextual tabs are offered.
/// The pinned LOK bridge does not yet report table/picture selection, so these stay inactive (and
/// their planned commands are disabled) until the backend exposes that state in P4b.
pub(crate) fn contextual_tabs(context: SelectionContext) -> Vec<ContextualTab> {
    let mut tabs = Vec::new();
    if context.table {
        tabs.extend_from_slice(TABLE_TABS);
    }
    if context.picture {
        tabs.extend_from_slice(PICTURE_TABS);
    }
    tabs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> CommandState {
        CommandState {
            core_crashed: false,
            zoom_dialog_available: true,
            untitled: false,
            has_recovery_draft: false,
            clipboard_selection: ClipboardSelectionVisual::Unknown,
            selection_context: SelectionContext::default(),
        }
    }

    #[test]
    fn registry_is_unique_and_groups_resolve() {
        let mut ids: Vec<_> = COMMAND_SPECS.iter().map(|spec| spec.id).collect();
        ids.sort_by_key(|id| format!("{id:?}"));
        ids.dedup();
        assert_eq!(ids.len(), COMMAND_SPECS.len(), "duplicate command specs");
        for group in RIBBON_GROUPS {
            assert!(!group.commands.is_empty(), "empty group {}", group.label);
            for command in group.commands {
                let _ = command_spec(*command);
            }
        }
        for command in [CommandId::Save, CommandId::Undo, CommandId::Redo] {
            let _ = command_spec(command);
        }
        for tab in RibbonTab::ALL {
            assert!(ribbon_groups(tab).next().is_some(), "tab {tab:?} has no registry groups");
        }
        assert_eq!(command_from_key("FontDialog"), Some(CommandId::FontDialog));
        assert_eq!(command_from_key("ParagraphDialog"), Some(CommandId::ParagraphDialog));
        assert_eq!(command_from_key("FontParagraphDialog"), Some(CommandId::FontDialog), "legacy persisted QAT key maps to the split Font dialog");
    }

    #[test]
    fn implemented_commands_enable_and_planned_commands_disable_with_reason() {
        let state = state();
        for id in [
            CommandId::Save,
            CommandId::SaveAs,
            CommandId::Undo,
            CommandId::Bold,
            CommandId::Find,
            CommandId::NewBlank,
            CommandId::ToggleNavPane,
            CommandId::ToggleStylesPane,
            CommandId::PrintPreview,
            CommandId::InsertPagebreak,
            CommandId::AlignRight,
            CommandId::IndentIncrease,
            CommandId::IndentDecrease,
            CommandId::HangingIndent,
            CommandId::ParagraphSpacingIncrease,
            CommandId::ParagraphSpacingDecrease,
            CommandId::SubScript,
            CommandId::SuperScript,
            CommandId::ClearFormatting,
            CommandId::FormattingMarks,
            CommandId::InsertTable,
            CommandId::InsertPicture,
            CommandId::OrientationLandscape,
            CommandId::OrientationPortrait,
            CommandId::PageSizeA4,
            CommandId::PageSizeLetter,
            CommandId::Ruler,
            CommandId::ZoomPageWidth,
            CommandId::ZoomPage,
            CommandId::ReadMode,
            CommandId::FocusMode,
            CommandId::VerticalRuler,
            CommandId::WordCountDialog,
            CommandId::FontDialog,
            CommandId::ParagraphDialog,
            CommandId::OutlineView,
            CommandId::DraftView,
        ] {
            assert_eq!(command_availability(id, state), Availability::Enabled, "{id:?}");
        }
        for (id, needle) in [
            (CommandId::FontSize, "font size"),
            (CommandId::FirstLineIndent, "indents"),
            (CommandId::RightIndent, "indents"),
            (CommandId::InsertLink, "Hyperlink"),
            (CommandId::PageMargins, "margins"),
            (CommandId::InsertCoverPage, "P4c"),
            (CommandId::InsertBlankPage, "P4c"),
            (CommandId::FormatPainter, "P4c"),
            (CommandId::InsertToc, "P4c"),
            (CommandId::ReviewComments, "P4c"),
            (CommandId::TableDesign, "P4c"),
            (CommandId::PageGaps, "configurable page-gap"),
            (CommandId::GoToPage, "GoToPage"),
            (CommandId::WebLayout, "Web Layout"),
            (CommandId::SideBySideView, "P5/P6"),
            (CommandId::SplitView, "P5/P6"),
        ] {
            assert!(matches!(command_availability(id, state), Availability::Disabled(reason) if reason.contains(needle)), "{id:?}");
            assert!(command_tooltip(id, state).contains(needle), "{id:?}: {}", command_tooltip(id, state));
        }
        assert!(matches!(command_availability(CommandId::DiscardDraft, state), Availability::Disabled(reason) if reason.contains("recovery")));
        let with_draft = CommandState { has_recovery_draft: true, ..state };
        assert_eq!(command_availability(CommandId::DiscardDraft, with_draft), Availability::Enabled);
        assert_eq!(backstage_availability(crate::document::BackstagePage::Options, state), Availability::Enabled);
        assert_eq!(backstage_availability(crate::document::BackstagePage::New, state), Availability::Enabled);
        assert_eq!(backstage_availability(crate::document::BackstagePage::Print, state), Availability::Enabled);

        let crashed = CommandState { core_crashed: true, ..state };
        assert!(matches!(command_availability(CommandId::Bold, crashed), Availability::Disabled(reason) if reason.contains("core")));
        assert_eq!(command_availability(CommandId::NewBlank, crashed), Availability::Enabled);
        assert_eq!(command_availability(CommandId::ZoomIn, crashed), Availability::Enabled);
        assert!(matches!(backstage_availability(crate::document::BackstagePage::ExportPdf, crashed), Availability::Disabled(_)));
    }

    #[test]
    fn clipboard_availability_is_confirmed_plaintext_only() {
        let unknown = state();
        for command in [CommandId::Cut, CommandId::Copy] {
            assert_eq!(command_availability(command, unknown), Availability::Disabled(i18n::t("Select text to copy or cut.")));
            let none = CommandState { clipboard_selection: ClipboardSelectionVisual::None, ..unknown };
            assert_eq!(command_availability(command, none), Availability::Disabled(i18n::t("No text is selected.")));
            let text = CommandState { clipboard_selection: ClipboardSelectionVisual::Text, ..unknown };
            assert_eq!(command_availability(command, text), Availability::Enabled);
            let graphic = CommandState { clipboard_selection: ClipboardSelectionVisual::Graphic, ..text };
            assert_eq!(
                command_availability(command, graphic),
                Availability::Disabled(i18n::t("Pictures and other non-text selections are not supported by the plain-text clipboard."))
            );
            let crashed = CommandState { core_crashed: true, ..text };
            assert_eq!(
                command_availability(command, crashed),
                Availability::Disabled(i18n::t("The document core is stopped; close or reopen the document before using this command."))
            );
        }
        assert_eq!(command_availability(CommandId::Paste, unknown), Availability::Enabled);
    }

    #[test]
    fn shortcuts_map_and_metadata_agree() {
        assert_eq!(command_for_shortcut(Key::S, Modifiers::COMMAND), Some(CommandId::Save));
        assert_eq!(command_for_shortcut(Key::S, Modifiers::COMMAND | Modifiers::SHIFT), Some(CommandId::SaveAs));
        assert_eq!(command_for_shortcut(Key::C, Modifiers::COMMAND), Some(CommandId::Copy));
        assert_eq!(command_for_shortcut(Key::Z, Modifiers::COMMAND), Some(CommandId::Undo));
        assert_eq!(command_for_shortcut(Key::Y, Modifiers::COMMAND), Some(CommandId::Redo));
        assert_eq!(command_for_shortcut(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT), Some(CommandId::Redo));
        assert_eq!(command_for_shortcut(Key::F, Modifiers::COMMAND), Some(CommandId::Find));
        assert_eq!(command_for_shortcut(Key::H, Modifiers::COMMAND), Some(CommandId::Replace));
        assert_eq!(command_for_shortcut(Key::B, Modifiers::COMMAND), Some(CommandId::Bold));
        assert_eq!(command_for_shortcut(Key::I, Modifiers::COMMAND), Some(CommandId::Italic));
        assert_eq!(command_for_shortcut(Key::U, Modifiers::COMMAND), Some(CommandId::Underline));
        assert_eq!(command_for_shortcut(Key::N, Modifiers::COMMAND), Some(CommandId::NewBlank));
        assert_eq!(command_for_shortcut(Key::P, Modifiers::COMMAND), Some(CommandId::PrintPreview));
        assert_eq!(command_for_shortcut(Key::S, Modifiers::NONE), None);
        assert_eq!(command_for_shortcut(Key::F, Modifiers::COMMAND | Modifiers::SHIFT), None);
        for id in SHORTCUT_COMMANDS {
            let shortcut = shortcut_for(*id).unwrap_or_else(|| panic!("{id:?} has no shortcut"));
            assert_eq!(command_for_shortcut(shortcut.key, shortcut.modifiers()), Some(*id));
            assert!(!shortcut.label().is_empty());
        }
        assert!(command_tooltip(CommandId::Save, state()).contains("Ctrl+S"));
    }

    #[test]
    fn command_search_matches_labels_shortcuts_and_disabled_commands() {
        let save = search_commands("save");
        assert!(save.contains(&CommandId::Save) && save.contains(&CommandId::SaveAs), "{save:?}");
        assert!(search_commands("ctrl+f").contains(&CommandId::Find));
        assert!(search_commands("Ctrl+Shift+S").contains(&CommandId::SaveAs));
        assert!(search_commands("hyperlink").contains(&CommandId::InsertLink), "disabled command searchable");
        assert!(search_commands("insert link").is_empty() || search_commands("link").contains(&CommandId::InsertLink));
        assert!(search_commands("  ").is_empty());
        assert!(search_commands("zzz-no-command").is_empty());
    }

    #[test]
    fn contextual_hook_returns_disabled_tabs_for_object_selection() {
        assert!(contextual_tabs(SelectionContext::default()).is_empty());
        let table = contextual_tabs(SelectionContext { table: true, picture: false });
        assert_eq!(table.len(), 2);
        assert!(table.iter().all(|tab| command_availability(tab.commands[0], state()) != Availability::Enabled));
        let picture = contextual_tabs(SelectionContext { picture: true, ..SelectionContext::default() });
        assert_eq!(picture.len(), 1);
        assert_eq!(picture[0].label, "Picture Format");
        assert_eq!(contextual_tabs(SelectionContext { table: true, picture: true }).len(), 3);
    }
}
