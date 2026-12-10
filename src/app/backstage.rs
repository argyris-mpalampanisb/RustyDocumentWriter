//! The File ("backstage") view.

use super::icons::{self, Icon};
use super::theme::{self, *};
use super::{i18n, tf, tr, App, Cmd};
use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Home,
    New,
    Open,
    Info,
    Theme,
    Options,
    Print,
}

pub fn show(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let full = ui.max_rect();
    let area = Rect::from_min_max(pos2(full.left(), ui.cursor().top()), full.right_bottom());
    let side = Rect::from_min_max(area.left_top(), pos2(area.left() + 220.0, area.bottom()));
    let content = Rect::from_min_max(pos2(side.right(), area.top()), area.right_bottom());
    let p = ui.painter().clone();
    p.rect_filled(side, 0.0, pal().backstage_side);
    p.rect_filled(content, 0.0, pal().backstage);
    let id = egui::Id::NULL.with("backstage-page");
    let mut page: Page = ui.data(|d| d.get_temp(id)).unwrap_or(Page::Home);
    if app.print.open {
        page = Page::Print;
        app.print.open = false;
    }

    let mut sui = ui.new_child(egui::UiBuilder::new().max_rect(side.shrink2(vec2(0.0, 10.0))));
    let item = |ui: &mut Ui, label: &str, icon: Option<Icon>, selected: bool| -> bool {
        let (rect, r) = ui.allocate_exact_size(vec2(side.width(), 40.0), Sense::click());
        if selected {
            ui.painter().rect_filled(rect, 0.0, pal().checked);
        } else if r.hovered() {
            ui.painter().rect_filled(rect, 0.0, pal().hover);
        }
        if let Some(ic) = icon {
            icons::paint(ui.painter(), ic, Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(18.0, 18.0)), pal().text);
        }
        ui.painter().text(pos2(rect.left() + 52.0, rect.center().y), Align2::LEFT_CENTER, tr(label), theme::ui_font(14.0), pal().text);
        r.clicked()
    };
    if item(&mut sui, "Back", Some(Icon::Prev), false) {
        app.backstage = false;
    }
    sui.add_space(8.0);
    if item(&mut sui, "file\u{4}Home", Some(Icon::Generic), page == Page::Home) {
        page = Page::Home;
    }
    if item(&mut sui, "New", Some(Icon::BlankPage), page == Page::New) {
        page = Page::New;
    }
    if item(&mut sui, "Open", Some(Icon::Envelopes), page == Page::Open) {
        page = Page::Open;
    }
    sui.add_space(8.0);
    sui.painter().hline((side.left() + 16.0)..=(side.right() - 16.0), sui.cursor().top(), Stroke::new(1.0, pal().sep));
    sui.add_space(8.0);
    if item(&mut sui, "Info", None, page == Page::Info) {
        page = Page::Info;
    }
    if item(&mut sui, "Theme", Some(Icon::DarkMode), page == Page::Theme) {
        page = Page::Theme;
    }
    if item(&mut sui, "Options", None, page == Page::Options) {
        page = Page::Options;
    }
    if item(&mut sui, "Save", None, false) {
        cmds.push(Cmd::Save);
        app.backstage = false;
    }
    if item(&mut sui, "Save As", None, false) {
        cmds.push(Cmd::SaveAs);
        app.backstage = false;
    }
    if item(&mut sui, "Print", None, page == Page::Print) {
        page = Page::Print;
        app.print.printers = None;
    }
    if item(&mut sui, "Export", None, false) {
        cmds.push(Cmd::Export);
        app.backstage = false;
    }
    if item(&mut sui, "Close", None, false) {
        cmds.push(Cmd::CloseDoc);
    }
    ui.data_mut(|d| d.insert_temp(id, page));

    let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(content.shrink2(vec2(40.0, 30.0))));
    match page {
        Page::Home | Page::New => {
            cui.label(egui::RichText::new(tr(if page == Page::Home { "Good day" } else { "New" })).size(26.0).color(pal().text));
            cui.add_space(16.0);
            let (rect, r) = cui.allocate_exact_size(vec2(150.0, 194.0), Sense::click());
            let pg = Rect::from_min_size(rect.min, vec2(150.0, 170.0));
            cui.painter().rect_filled(pg, 2.0, Color32::WHITE);
            if r.hovered() {
                cui.painter().rect_stroke(pg, 2.0, Stroke::new(2.0, pal().accent), StrokeKind::Outside);
            }
            cui.painter().text(pos2(rect.center().x, pg.bottom() + 14.0), Align2::CENTER_CENTER, tr("Blank document"), theme::ui_font(13.0), pal().text);
            if r.clicked() {
                cmds.push(Cmd::New);
                app.backstage = false;
            }
            if page == Page::Home {
                cui.add_space(24.0);
                recent_list(app, &mut cui, cmds);
            }
        }
        Page::Open => {
            cui.label(egui::RichText::new(tr("Open")).size(26.0).color(pal().text));
            cui.add_space(16.0);
            if cui.add(egui::Button::new(egui::RichText::new(format!("  {}  ", tr("Browse…"))).size(14.0)).min_size(vec2(140.0, 34.0))).clicked() {
                cmds.push(Cmd::Open);
            }
            cui.add_space(20.0);
            recent_list(app, &mut cui, cmds);
        }
        Page::Theme => theme_page(app, &mut cui),
        Page::Print => super::print_ui::page(app, &mut cui, cmds),
        Page::Options => options_page(app, &mut cui, cmds),
        Page::Info => {
            cui.label(egui::RichText::new(tr("Info")).size(26.0).color(pal().text));
            cui.add_space(12.0);
            let path = app.doc.path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| tr("Not saved yet").into());
            cui.label(egui::RichText::new(app.doc_title()).size(18.0).color(pal().text));
            cui.label(egui::RichText::new(path).color(pal().text_dim));
            cui.add_space(16.0);
            let pages = app.layout.as_ref().map(|l| l.pages.len()).unwrap_or(0);
            egui::Grid::new("info").num_columns(2).spacing([30.0, 8.0]).show(&mut cui, |ui| {
                ui.label(tr("Pages"));
                ui.label(pages.to_string());
                ui.end_row();
                ui.label(tr("Words"));
                ui.label(app.word_count().to_string());
                ui.end_row();
                ui.label(tr("Parts in package"));
                ui.label(app.doc.package.parts.len().to_string());
                ui.end_row();
                ui.label(tr("Compatibility mode"));
                ui.label(match app.doc.settings.compat_mode {
                    15 => tr("Mode 15 (current)").to_string(),
                    14 => tr("Mode 14").to_string(),
                    12 => tr("Mode 12").to_string(),
                    n => tf("Legacy ({})", &[&n]),
                });
                ui.end_row();
                ui.label(tr("Styles"));
                ui.label(app.doc.styles.map.len().to_string());
                ui.end_row();
            });
            cui.add_space(20.0);
            cui.label(egui::RichText::new(tr("Inspect Document")).size(17.0).color(pal().text));
            cui.label(egui::RichText::new(tr("Before sharing this file, check it for comments, tracked changes, author names, hidden text, picture locations and other information you may not want others to see.")).color(pal().text_dim));
            cui.add_space(6.0);
            if cui.add(egui::Button::new(egui::RichText::new(format!("  {}  ", tr("Check for Issues…"))).size(14.0)).min_size(vec2(160.0, 32.0))).clicked() {
                cmds.push(Cmd::InspectDocument);
                app.backstage = false;
            }
            if !app.doc.warnings.is_empty() {
                cui.add_space(12.0);
                for w in &app.doc.warnings {
                    cui.colored_label(Color32::from_rgb(0xF0, 0xA0, 0x40), super::i18n::tr_msg(w));
                }
            }
        }
    }
}

fn recent_list(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    let width = ui.available_width().min(700.0);
    // Header row: "Recent" on the left, "Clear all" on the right.
    let (hdr, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    ui.painter().text(hdr.left_center(), Align2::LEFT_CENTER, tr("Recent"), theme::ui_font(15.0), pal().text);
    if !app.recent.is_empty() {
        let galley = ui.painter().layout_no_wrap(tr("Clear all").into(), theme::ui_font(12.5), pal().accent_text);
        let cr = Rect::from_min_size(pos2(hdr.right() - galley.size().x - 8.0, hdr.center().y - 10.0), vec2(galley.size().x + 8.0, 20.0));
        let r = ui.interact(cr, egui::Id::NULL.with("recent-clear"), Sense::click()).on_hover_text(tr("Remove every document from the Recent list"));
        if r.hovered() {
            ui.painter().rect_filled(cr, 3.0, pal().hover);
        }
        ui.painter().galley(pos2(cr.left() + 4.0, cr.center().y - galley.size().y / 2.0), galley, pal().accent_text);
        if r.clicked() {
            cmds.push(Cmd::ClearRecent);
        }
    }
    ui.add_space(6.0);
    if !app.settings.remember_recent {
        ui.label(egui::RichText::new(tr("Recently opened documents aren't remembered (File ▸ Options ▸ Privacy).")).color(pal().text_dim));
        return;
    }
    if app.recent.is_empty() {
        ui.label(egui::RichText::new(tr("Documents you open will show up here.")).color(pal().text_dim));
        return;
    }
    egui::ScrollArea::vertical().id_salt("recent-scroll").auto_shrink([false, true]).show(ui, |ui| {
        for p in app.recent.clone() {
            recent_row(ui, &p, width, cmds);
        }
    });
}

fn recent_row(ui: &mut Ui, p: &std::path::Path, width: f32, cmds: &mut Vec<Cmd>) {
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let dir = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
    let (rect, r) = ui.allocate_exact_size(vec2(width, 44.0), Sense::click());
    // The remove button sits on top of the row, so it takes the click when hovered.
    let xr = Rect::from_center_size(pos2(rect.right() - 22.0, rect.center().y), vec2(26.0, 26.0));
    let xresp = ui.interact(xr, egui::Id::NULL.with(("recent-remove", p)), Sense::click()).on_hover_text(tr("Remove from list"));
    let row_hot = r.hovered() || xresp.hovered() || r.context_menu_opened();
    let painter = ui.painter_at(rect);
    if row_hot {
        painter.rect_filled(rect, 4.0, pal().hover);
    }
    icons::paint(&painter, Icon::Generic, Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(20.0, 24.0)), pal().accent_text);
    // Clip long names/paths before the remove button instead of running under it.
    let text_clip = Rect::from_min_max(rect.min, pos2(xr.left() - 6.0, rect.bottom()));
    let tp = ui.painter_at(text_clip);
    tp.text(pos2(rect.left() + 44.0, rect.top() + 14.0), Align2::LEFT_CENTER, &name, theme::ui_font(13.5), pal().text);
    tp.text(pos2(rect.left() + 44.0, rect.top() + 31.0), Align2::LEFT_CENTER, &dir, theme::ui_font(11.5), pal().text_dim);
    if row_hot {
        if xresp.hovered() {
            painter.rect_filled(xr, 4.0, pal().pressed);
        }
        let c = xr.center();
        let s = 4.5;
        let stroke = Stroke::new(1.4, if xresp.hovered() { pal().text } else { pal().text_dim });
        painter.line_segment([c + vec2(-s, -s), c + vec2(s, s)], stroke);
        painter.line_segment([c + vec2(-s, s), c + vec2(s, -s)], stroke);
    }
    if xresp.clicked() {
        cmds.push(Cmd::RemoveRecent(p.to_path_buf()));
    } else if r.clicked() {
        cmds.push(Cmd::OpenPath(p.to_path_buf()));
    }
    let r = r.on_hover_text(p.display().to_string());
    r.context_menu(|ui| {
        ui.set_min_width(180.0);
        if ui.button(tr("Open")).clicked() {
            cmds.push(Cmd::OpenPath(p.to_path_buf()));
        }
        if ui.button(tr("Copy path")).clicked() {
            ui.ctx().copy_text(p.display().to_string());
        }
        ui.separator();
        if ui.button(tr("Remove from list")).clicked() {
            cmds.push(Cmd::RemoveRecent(p.to_path_buf()));
        }
        if ui.button(tr("Clear all recent documents")).clicked() {
            cmds.push(Cmd::ClearRecent);
        }
    });
}

/// File ▸ Theme: every UI theme as a miniature window, grouped by where it comes from.
fn theme_page(app: &mut App, ui: &mut Ui) {
    ui.label(egui::RichText::new(tr("Theme")).size(26.0).color(pal().text));
    ui.label(egui::RichText::new(tr("Colours for the ribbon, menus and the area around the pages. Your documents are not changed.")).color(pal().text_dim));
    if app.settings.follow_system {
        ui.label(
            egui::RichText::new(tf(
                "Following your system's appearance: light mode uses {}, dark mode uses {}. Picking a theme replaces the one for its mode.",
                &[&tr(&app.settings.light_theme), &tr(&app.settings.dark_theme)],
            ))
            .color(pal().accent_text),
        );
    }
    ui.add_space(8.0);
    let mut pick = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for source in ["Word", "VS Code", "Zed"] {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(source).size(15.0).color(pal().text));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
                for (i, p) in theme::PALETTES.iter().enumerate().filter(|(_, p)| p.source == source) {
                    if theme_card(ui, p, i == theme::current()).clicked() {
                        pick = Some(i);
                    }
                }
            });
        }
        ui.add_space(20.0);
    });
    if let Some(i) = pick {
        app.change_settings(|s| s.choose_theme(i));
    }
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(egui::RichText::new(tr(title)).size(16.0).color(pal().text));
    let y = ui.cursor().top() + 2.0;
    ui.painter().hline(ui.max_rect().left()..=(ui.max_rect().left() + 520.0), y, Stroke::new(1.0, pal().sep));
    ui.add_space(8.0);
}

fn theme_combo(ui: &mut Ui, id: &str, value: &mut String, only_dark: Option<bool>) {
    egui::ComboBox::from_id_salt(id).width(220.0).height(420.0).selected_text(tr(value).to_string()).show_ui(ui, |ui| {
        for p in theme::PALETTES.iter().filter(|p| only_dark.is_none_or(|d| p.dark == d)) {
            let label = format!("{}  ·  {}", tr(p.name), p.source);
            if ui.selectable_label(*value == p.name, label).clicked() {
                *value = p.name.to_string();
            }
        }
    });
}

/// A round colour button; returns true when clicked.
fn accent_chip(ui: &mut Ui, color: Color32, selected: bool, tip: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let p = ui.painter();
    p.circle_filled(rect.center(), 10.0, color);
    if selected {
        p.circle_stroke(rect.center(), 12.5, Stroke::new(2.0, pal().text));
    } else if r.hovered() {
        p.circle_stroke(rect.center(), 12.5, Stroke::new(1.0, pal().border()));
    }
    r.on_hover_text(tr(tip)).clicked()
}

/// File ▸ Options: appearance, ribbon and status bar, editing.
fn options_page(app: &mut App, ui: &mut Ui, cmds: &mut Vec<Cmd>) {
    ui.label(egui::RichText::new(tr("Options")).size(26.0).color(pal().text));
    ui.label(egui::RichText::new(tr("Changes apply right away and are remembered.")).color(pal().text_dim));
    let mut s = app.settings.clone();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        section(ui, "Language");
        ui.horizontal(|ui| {
            ui.label(tr("Interface language"));
            let native = |l: i18n::Lang| i18n::LANGS.iter().find(|x| x.0 == l).map_or("", |x| x.2);
            let system = tf("Same as the system ({})", &[&native(i18n::system())]);
            let shown = i18n::from_code(&s.language).map_or(system.clone(), |l| native(l).to_string());
            egui::ComboBox::from_id_salt("opt-language").width(220.0).selected_text(shown).show_ui(ui, |ui| {
                ui.selectable_value(&mut s.language, "system".to_string(), system);
                for (_, code, name) in i18n::LANGS {
                    ui.selectable_value(&mut s.language, code.to_string(), *name);
                }
            });
        });

        section(ui, "Appearance");
        ui.radio_value(&mut s.follow_system, false, tr("Use one theme"));
        if !s.follow_system {
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                theme_combo(ui, "opt-theme", &mut s.theme, None);
            });
        }
        ui.radio_value(&mut s.follow_system, true, tr("Match the system's light or dark mode"));
        if s.follow_system {
            egui::Grid::new("opt-modes").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label(tr("Light mode"));
                });
                theme_combo(ui, "opt-light", &mut s.light_theme, Some(false));
                ui.end_row();
                ui.horizontal(|ui| {
                    ui.add_space(24.0);
                    ui.label(tr("Dark mode"));
                });
                theme_combo(ui, "opt-dark", &mut s.dark_theme, Some(true));
                ui.end_row();
            });
            if ui.ctx().system_theme().is_none() {
                ui.label(egui::RichText::new(tr("Your system doesn't report light or dark mode, so the single theme above is used.")).small().color(pal().text_dim));
            }
        }
        ui.add_space(10.0);
        ui.label(tr("Accent colour"));
        ui.horizontal_wrapped(|ui| {
            let own = theme::PALETTES[theme::current()].accent;
            if accent_chip(ui, own, s.accent.is_none(), "The theme's own accent") {
                s.accent = None;
            }
            ui.add_space(6.0);
            for (name, c) in super::settings::ACCENTS {
                if accent_chip(ui, *c, s.accent == Some(*c), name) {
                    s.accent = Some(*c);
                }
            }
            let mut custom = s.accent.unwrap_or(own);
            if ui.color_edit_button_srgba(&mut custom).on_hover_text(tr("Any colour")).changed() {
                s.accent = Some(custom);
            }
        });
        ui.add_space(10.0);
        ui.label(tr("Interface size"));
        ui.horizontal(|ui| {
            for &k in super::settings::SCALES {
                if ui.selectable_label((s.ui_scale - k).abs() < 0.01, format!("{}%", (k * 100.0).round())).clicked() {
                    s.ui_scale = k;
                }
            }
        });

        section(ui, "Ribbon and status bar");
        ui.checkbox(&mut s.ribbon_collapsed, tr("Collapse the ribbon to its tabs (Ctrl+F1, or double-click a tab)"));
        ui.checkbox(&mut s.show_status_bar, tr("Show the status bar"));
        ui.add_enabled_ui(s.show_status_bar, |ui| {
            ui.indent("status-items", |ui| {
                ui.checkbox(&mut s.status_page, tr("Page number"));
                ui.checkbox(&mut s.status_words, tr("Word count"));
                ui.checkbox(&mut s.status_language, tr("Language"));
                ui.checkbox(&mut s.status_accessibility, tr("Accessibility"));
                ui.checkbox(&mut s.status_view, tr("View shortcuts"));
                ui.checkbox(&mut s.status_zoom, tr("Zoom slider"));
                ui.label(egui::RichText::new(tr("Tip: right-click the status bar to change these too.")).small().color(pal().text_dim));
            });
        });

        section(ui, "Editing");
        ui.checkbox(&mut s.caret_blink, tr("Blinking cursor"));
        ui.horizontal(|ui| {
            ui.label(tr("Cursor width"));
            ui.add(egui::Slider::new(&mut s.caret_width, 1.0..=4.0).step_by(0.5).suffix(" px"));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Zoom when starting"));
            egui::ComboBox::from_id_salt("opt-zoom").selected_text(format!("{}%", (s.start_zoom * 100.0).round())).show_ui(ui, |ui| {
                for z in [0.75f32, 1.0, 1.2, 1.5, 2.0] {
                    if ui.selectable_label((s.start_zoom - z).abs() < 0.01, format!("{}%", (z * 100.0).round())).clicked() {
                        s.start_zoom = z;
                    }
                }
            });
        });
        ui.checkbox(&mut s.show_ruler, tr("Show the ruler"));
        ui.checkbox(&mut s.show_nav, tr("Show the navigation pane"));

        section(ui, "Personalize your copy of RustyDocumentWriter");
        egui::Grid::new("opt-user").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(tr("User name"));
            ui.add(egui::TextEdit::singleline(&mut s.user_name).desired_width(240.0));
            ui.end_row();
            ui.label(tr("Initials"));
            ui.add(egui::TextEdit::singleline(&mut s.user_initials).desired_width(80.0));
            ui.end_row();
        });

        section(ui, "Save");
        ui.horizontal(|ui| {
            ui.label(tr("Save AutoRecover information every"));
            let shown = |m: u32| if m == 0 { tr("Never").to_string() } else { tf("{} min", &[&m]) };
            egui::ComboBox::from_id_salt("opt-autorecover").selected_text(shown(s.autorecover_minutes)).show_ui(ui, |ui| {
                for m in [1u32, 2, 5, 10, 0] {
                    ui.selectable_value(&mut s.autorecover_minutes, m, shown(m));
                }
            });
        });
        let where_ = super::recovery::dir().map(|d| d.display().to_string()).unwrap_or_default();
        ui.label(egui::RichText::new(tf("While a document has unsaved changes, a copy is kept in {} (on this computer only). If RustyDocumentWriter closes unexpectedly, the next start offers it back.", &[&where_])).small().color(pal().text_dim));
        if let Some(e) = &app.recovery.error {
            ui.colored_label(Color32::from_rgb(0xF0, 0xA0, 0x40), tf("The last AutoRecover copy couldn't be written: {}", &[&super::i18n::tr_msg(e)]));
        }
        ui.add_space(6.0);
        ui.checkbox(&mut s.autosave, tr("AutoSave: save changes to the document's file automatically (also the switch in the title bar)"));

        section(ui, "Privacy");
        ui.checkbox(&mut s.remember_recent, tr("Remember recently opened documents (the Recent list under File ▸ Home and Open)"));
        ui.label(egui::RichText::new(tr("When this is off, RustyDocumentWriter keeps no list of the documents you open, and turning it off clears the list it already has.")).small().color(pal().text_dim));

        section(ui, "Proofing");
        ui.checkbox(&mut s.check_spelling, tr("Check spelling as you type"));
        ui.checkbox(&mut s.check_grammar, tr("Check grammar with spelling"));
        let langs = rusty_document_writer::proofing::available_languages();
        ui.label(egui::RichText::new(if langs.is_empty() { tr("No spelling dictionaries were found. Install Hunspell dictionaries (or LibreOffice) to check spelling.").to_string() } else { tf("Spelling dictionaries: {}", &[&langs.join(", ")]) }).small().color(pal().text_dim));
        ui.label(egui::RichText::new(tr("English (United States) and Greek are built in, so they work on every computer. Hunspell dictionaries you put in the dictionaries folder (or install on the system) are used first.")).small().color(pal().text_dim));
        if let Some(p) = super::cmds2::custom_dic_path() {
            ui.label(egui::RichText::new(tf("Custom dictionary (words you add, one per line; copy it to take them to another computer): {}", &[&p.display().to_string()])).small().color(pal().text_dim));
        }
        ui.add_space(4.0);
        if ui.button(tr("Recheck Document")).on_hover_text(tr("Check the whole document again: words ignored with Ignore All are marked again, and the custom dictionary is reloaded")).clicked() {
            cmds.push(Cmd::RecheckDocument);
        }

        ui.add_space(18.0);
        if ui.button(tr("Restore all defaults")).clicked() {
            // Keep the language: resetting it could switch to one the user can't read.
            s = super::settings::Settings { language: s.language.clone(), ..Default::default() };
        }
        ui.add_space(20.0);
    });
    if s != app.settings {
        app.show_ruler = s.show_ruler;
        app.show_nav = s.show_nav;
        app.change_settings(|x| *x = s);
    }
}

/// A miniature of the app drawn in palette `t`.
fn theme_card(ui: &mut Ui, t: &theme::Palette, selected: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(vec2(176.0, 132.0), Sense::click());
    let p = ui.painter();
    let win = Rect::from_min_size(rect.min, vec2(rect.width(), 104.0));
    p.rect_filled(win, 6.0, t.canvas);
    let title = Rect::from_min_size(win.min, vec2(win.width(), 14.0));
    p.rect_filled(title, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, t.bg);
    p.circle_filled(pos2(title.left() + 8.0, title.center().y), 2.5, t.accent);
    p.hline((title.left() + 14.0)..=(title.left() + 50.0), title.center().y, Stroke::new(2.0, t.text_dim));
    let ribbon = Rect::from_min_size(pos2(win.left(), title.bottom()), vec2(win.width(), 28.0));
    p.rect_filled(ribbon, 0.0, t.ribbon);
    p.hline(ribbon.x_range(), ribbon.bottom(), Stroke::new(1.0, t.sep));
    // Tabs, one of them hovered, and a couple of "buttons".
    for (k, w) in [16.0, 20.0, 14.0, 18.0].into_iter().enumerate() {
        let x = ribbon.left() + 8.0 + k as f32 * 26.0;
        if k == 1 {
            p.rect_filled(Rect::from_min_size(pos2(x - 2.0, ribbon.top() + 3.0), vec2(w + 4.0, 8.0)), 2.0, t.hover);
        }
        p.hline(x..=(x + w), ribbon.top() + 7.0, Stroke::new(2.0, if k == 0 { t.accent_text } else { t.text }));
    }
    for k in 0..4 {
        let b = Rect::from_min_size(pos2(ribbon.left() + 8.0 + k as f32 * 16.0, ribbon.top() + 14.0), vec2(12.0, 10.0));
        if k == 2 {
            p.rect_filled(b.expand(1.0), 2.0, t.checked);
        }
        p.rect_filled(b.shrink(2.5), 1.0, t.icon);
    }
    let share = Rect::from_min_size(pos2(ribbon.right() - 34.0, ribbon.top() + 14.0), vec2(26.0, 10.0));
    p.rect_filled(share, 2.0, t.accent);
    p.hline((share.left() + 6.0)..=(share.right() - 6.0), share.center().y, Stroke::new(1.5, Color32::WHITE));
    // A page on the canvas.
    let page = Rect::from_min_max(pos2(win.center().x - 30.0, ribbon.bottom() + 8.0), pos2(win.center().x + 30.0, win.bottom()));
    p.rect_filled(page, 0.0, Color32::WHITE);
    for k in 0..4 {
        let y = page.top() + 10.0 + k as f32 * 6.0;
        p.hline((page.left() + 8.0)..=(page.right() - if k == 3 { 24.0 } else { 8.0 }), y, Stroke::new(1.5, Color32::from_gray(0x9A)));
    }
    let outline = if selected { pal().accent_text } else if r.hovered() { pal().border() } else { pal().sep };
    p.rect_stroke(win, 6.0, Stroke::new(if selected { 2.5 } else { 1.0 }, outline), StrokeKind::Outside);
    let label = if selected { format!("✓ {}", tr(t.name)) } else { tr(t.name).to_string() };
    p.text(pos2(rect.left() + 2.0, win.bottom() + 15.0), Align2::LEFT_CENTER, label, theme::ui_font(13.0), if selected { pal().accent_text } else { pal().text });
    r.on_hover_text(format!("{} ({})", tr(t.name), tr(if t.dark { "dark" } else { "light" })))
}
