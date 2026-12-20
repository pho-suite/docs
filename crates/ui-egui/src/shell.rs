//! P1 desktop shell: Backstage, ribbon frame, document placeholder and status bar.
//!
//! P1 deliberately has no document core, no LibreOfficeKit bridge and no file I/O.

use egui::{Align, Layout, RichText, Ui};
use pho_theme::ControlSize;
use pho_ui::buttons::Button;
use pho_ui::contract::{Props as _, Show as _};
use pho_ui::style::Variant;

use crate::i18n;
use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RibbonTab {
    Home,
    Insert,
    Layout,
    References,
    Review,
    View,
}

impl RibbonTab {
    const ALL: [RibbonTab; 6] = [RibbonTab::Home, RibbonTab::Insert, RibbonTab::Layout, RibbonTab::References, RibbonTab::Review, RibbonTab::View];

    fn label(self) -> &'static str {
        match self {
            Self::Home => i18n::t("Home"),
            Self::Insert => i18n::t("Insert"),
            Self::Layout => i18n::t("Layout"),
            Self::References => i18n::t("References"),
            Self::Review => i18n::t("Review"),
            Self::View => i18n::t("View"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackstagePage {
    Home,
    New,
    Open,
    Info,
    Save,
    SaveAs,
    Print,
    ExportPdf,
    Options,
    Recent,
}

impl BackstagePage {
    const ALL: [BackstagePage; 10] = [
        BackstagePage::Home,
        BackstagePage::New,
        BackstagePage::Open,
        BackstagePage::Info,
        BackstagePage::Save,
        BackstagePage::SaveAs,
        BackstagePage::Print,
        BackstagePage::ExportPdf,
        BackstagePage::Options,
        BackstagePage::Recent,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Home => i18n::t("Home"),
            Self::New => i18n::t("New"),
            Self::Open => i18n::t("Open"),
            Self::Info => i18n::t("Info"),
            Self::Save => i18n::t("Save"),
            Self::SaveAs => i18n::t("Save As"),
            Self::Print => i18n::t("Print"),
            Self::ExportPdf => i18n::t("Export PDF"),
            Self::Options => i18n::t("Options"),
            Self::Recent => i18n::t("Recent"),
        }
    }
}

pub(crate) struct Shell {
    backstage: bool,
    backstage_page: BackstagePage,
    tab: RibbonTab,
}

impl Shell {
    pub(crate) fn new() -> Self {
        Self { backstage: false, backstage_page: BackstagePage::Home, tab: RibbonTab::Home }
    }

    pub(crate) fn show(&mut self, ui: &mut Ui) {
        if self.backstage {
            self.show_backstage(ui);
        } else {
            self.show_shell(ui);
        }
    }

    fn show_shell(&mut self, ui: &mut Ui) {
        let tokens = theme::tokens(ui);
        let mut open_backstage = false;

        egui::Panel::top("pho-docs-top").exact_size(theme::size::TOP_BAR).show_separator_line(false).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if button(ui, i18n::t("File"), Variant::PRIMARY) {
                    open_backstage = true;
                }
                ui.add_space(theme::spacing::MD);
                ui.label(RichText::new("PHO Docs").strong().color(tokens.text_primary));
            });
        });
        if open_backstage {
            self.backstage = true;
            ui.ctx().request_repaint();
            return;
        }

        egui::Panel::top("pho-docs-tabs").exact_size(theme::size::TAB_BAR).show_separator_line(true).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                for tab in RibbonTab::ALL {
                    let variant = if tab == self.tab { Variant::PRIMARY } else { Variant::GHOST };
                    if button(ui, tab.label(), variant) {
                        self.tab = tab;
                    }
                }
            });
        });

        egui::Panel::top("pho-docs-ribbon").exact_size(theme::size::RIBBON).show_separator_line(true).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(theme::spacing::SM);
                ui.label(RichText::new(self.tab.label()).strong().color(tokens.text_primary));
                ui.label(
                    RichText::new(i18n::tf("This ribbon is a P1 placeholder; {tab} commands arrive in P3/P4.", &[("tab", self.tab.label())]))
                        .color(tokens.text_secondary),
                );
            });
        });

        self.show_status_bar(ui);

        egui::CentralPanel::default().frame(egui::Frame::new().fill(tokens.surface)).show(ui, |ui| {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(theme::spacing::XL);
                    ui.heading(i18n::t("P1 shell only: no document is open."));
                    ui.label(i18n::t("Document canvas will sit here after P2 connects the LibreOffice core."));
                });
            });
        });
    }

    fn show_backstage(&mut self, ui: &mut Ui) {
        let tokens = theme::tokens(ui);
        let mut close = false;

        egui::Panel::top("pho-docs-backstage-top").exact_size(theme::size::TOP_BAR).show_separator_line(false).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if button(ui, i18n::t("Back"), Variant::GHOST) {
                    close = true;
                }
                ui.add_space(theme::spacing::MD);
                ui.label(RichText::new(i18n::t("Backstage")).strong().color(tokens.text_primary));
            });
        });
        if close {
            self.backstage = false;
            ui.ctx().request_repaint();
            return;
        }

        egui::Panel::left("pho-docs-backstage-nav").exact_size(theme::size::NAV).resizable(false).show_separator_line(true).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(theme::spacing::SM);
                for page in BackstagePage::ALL {
                    let variant = if page == self.backstage_page { Variant::PRIMARY } else { Variant::GHOST };
                    if button(ui, page.label(), variant) {
                        self.backstage_page = page;
                    }
                }
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(theme::spacing::XL);
                ui.heading(self.backstage_page.label());
                ui.add_space(theme::spacing::SM);
                ui.label(i18n::t("Backstage is the File view: New, Open, Info, Save, Save As, Print, Export PDF, Options and Recent arrive with the document core."));
            });
        });
    }

    fn show_status_bar(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("pho-docs-status").exact_size(theme::size::STATUS_BAR).show_separator_line(true).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(i18n::t("Ready"));
                ui.separator();
                ui.label(i18n::tf("Page {page} of {count}", &[("page", "1"), ("count", "1")]));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let code = i18n::language();
                    let next = if code == "vi" { "en" } else { "vi" };
                    let label = if code == "vi" { i18n::t("Tiếng Việt") } else { i18n::t("English") };
                    let tip = i18n::t("Language");
                    let output = Button::new(label).variant(Variant::GHOST).size(ControlSize::Sm).show(ui);
                    let clicked = output.clicked();
                    output.response.on_hover_text(tip);
                    if clicked && i18n::set_language(next) {
                        crate::install_ui_fonts(ui.ctx(), next);
                        ui.ctx().request_repaint();
                    }
                });
            });
        });
    }
}

fn button(ui: &mut Ui, label: &str, variant: Variant) -> bool {
    Button::new(label.to_owned()).variant(variant).size(ControlSize::Sm).show(ui).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_starts_on_home_with_backstage_closed() {
        let shell = Shell::new();
        assert!(!shell.backstage);
        assert_eq!(shell.tab, RibbonTab::Home);
        assert_eq!(shell.backstage_page, BackstagePage::Home);
    }

    #[test]
    fn all_tabs_and_backstage_pages_have_labels() {
        for tab in RibbonTab::ALL {
            assert!(!tab.label().is_empty());
        }
        for page in BackstagePage::ALL {
            assert!(!page.label().is_empty());
        }
    }
}
