//! Commands of the References and Review tabs (and Insert ▸ Links / Comment), and the
//! editing restrictions (Review ▸ Protect) applied to every command.

use super::review_ui::{self, Side};
use super::{refs_ui, tr, App, Cmd, Dialog};
use rusty_document_writer::document::Document;
use rusty_document_writer::edit::{self, Pos};
use rusty_document_writer::layout::Story;
use rusty_document_writer::references::{self, LinkTarget};
use rusty_document_writer::{proofing, review};

/// Commands that never change the document (allowed under any protection).
fn read_only(cmd: &Cmd) -> bool {
    matches!(
        cmd,
        Cmd::New
            | Cmd::Open
            | Cmd::OpenPath(_)
            | Cmd::Export
            | Cmd::ToggleRibbon
            | Cmd::RemoveRecent(_)
            | Cmd::ClearRecent
            | Cmd::Save
            | Cmd::SaveAs
            | Cmd::CloseDoc
            | Cmd::Copy
            | Cmd::ShowMarks
            | Cmd::Find
            | Cmd::FindAdvanced
            | Cmd::GoToDialog
            | Cmd::SelectAll
            | Cmd::SelectObjects
            | Cmd::SelectParagraph
            | Cmd::Zoom(_)
            | Cmd::ZoomOnePage
            | Cmd::ZoomPageWidth
            | Cmd::ToggleRuler
            | Cmd::ToggleNav
            | Cmd::DarkPage
            | Cmd::WordCount
            | Cmd::SpellIgnore(_)
            | Cmd::SpellAdd(_)
            | Cmd::RecheckDocument
            | Cmd::About
            | Cmd::SetView(_)
            | Cmd::MultiPage
            | Cmd::ToggleGridlines
            | Cmd::NewWindow
            | Cmd::ArrangeAll
            | Cmd::Split
            | Cmd::FocusWindow(_)
            | Cmd::OutlineShowLevel(_)
            | Cmd::OutlineExpand(_)
            | Cmd::Print
            | Cmd::Unsupported(_)
            | Cmd::NextNote(..)
            | Cmd::ShowNotes
            | Cmd::GoTo(_)
            | Cmd::GoToBookmark(_)
            | Cmd::GoToComment(_)
            | Cmd::PrevComment
            | Cmd::NextComment
            | Cmd::ToggleComments
            | Cmd::SetMarkup(_)
            | Cmd::ReviewingPane
            | Cmd::NextChange(_)
            | Cmd::Spelling
            | Cmd::Thesaurus
            | Cmd::ReadAloud
            | Cmd::Accessibility
            | Cmd::CompareDialog
            | Cmd::ApplyCompare(..)
            | Cmd::ProtectDialog
            | Cmd::ApplyProtection(None)
            | Cmd::SetAsDefault
            | Cmd::ManageSources
    )
}

impl App {
    /// Is editing blocked by Restrict Editing? (Shows why when it is.)
    pub fn blocked(&mut self, cmd: Option<&Cmd>) -> bool {
        // Mailings ▸ Preview Results shows merged text: edits wait until it's turned off.
        if self.mail.preview && !cmd.is_some_and(|c| read_only(c) || matches!(c, Cmd::Mail(_) | Cmd::Undo | Cmd::Redo)) {
            if matches!(self.dialog, Dialog::None) {
                self.dialog = Dialog::Message(tr("Preview Results").into(), tr("You're previewing merged results. Turn off Preview Results (Mailings tab) to edit the document.").into());
            }
            return true;
        }
        let Some(mode) = self.doc.settings.protection.clone() else { return false };
        if cmd.is_some_and(read_only) {
            return false;
        }
        let comment_cmd = cmd.is_some_and(|c| matches!(c, Cmd::NewComment | Cmd::SetCommentText(..) | Cmd::DeleteComment(_)));
        let review_cmd = cmd.is_some_and(|c| matches!(c, Cmd::Resolve(..) | Cmd::ResolveOne(..) | Cmd::TrackChanges(_)));
        let ok = match mode.as_str() {
            "comments" => comment_cmd,
            "trackedChanges" => !review_cmd,
            _ => false,
        };
        if !ok && matches!(self.dialog, Dialog::None) {
            self.dialog = Dialog::Message(tr("Restrict Editing").into(), tr("This document is protected. Stop the protection (Review ▸ Protect) to make this change.").into());
        }
        !ok
    }

    /// The proofing language at the caret.
    pub fn caret_lang(&self) -> String {
        let p = edit::para(&self.doc, &self.caret);
        let res = self.doc.resolver();
        let pp = res.para(p.and_then(|p| p.ppr.as_ref()), None);
        let rpr = p.and_then(|p| p.rpr_at(self.caret.off.max(1)));
        res.run(&pp.style_id, rpr.as_ref(), None).lang.unwrap_or_else(|| "en-US".into())
    }

    /// The selection, or the word at the caret.
    fn word_range(&self) -> (Pos, Pos) {
        if self.has_sel() {
            return self.sel();
        }
        match edit::para(&self.doc, &self.caret) {
            Some(p) => {
                let (s, e) = edit::word_at(p, self.caret.off);
                (Pos { off: s, ..self.caret.clone() }, Pos { off: e, ..self.caret.clone() })
            }
            None => (self.caret.clone(), self.caret.clone()),
        }
    }

    fn go(&mut self, p: Pos) {
        let p = edit::clamp(&self.doc, &p);
        self.caret = p.clone();
        self.anchor = p;
        self.scroll_to_caret = true;
        self.update_toolbar();
    }

    fn select(&mut self, a: Pos, b: Pos) {
        self.anchor = edit::clamp(&self.doc, &a);
        self.caret = edit::clamp(&self.doc, &b);
        self.scroll_to_caret = true;
    }

    /// An edit as one undo step, with the layout redone.
    fn edit_doc<R>(&mut self, kind: &'static str, f: impl FnOnce(&mut Document) -> R) -> R {
        self.checkpoint(kind);
        let r = f(&mut self.doc);
        self.invalidate();
        r
    }

    fn top_block(&self) -> usize {
        if self.caret.story == Story::Body { self.caret.path.first().copied().unwrap_or(0) } else { 0 }
    }

    /// Move to the next spelling/grammar issue from the caret.
    fn next_issue(&mut self) {
        let from = if self.caret.story == Story::Body { self.sel().1 } else { edit::start_of_doc(&self.doc) };
        let grammar = self.settings.check_grammar;
        let issue = proofing::next_issue(&mut self.speller, &self.doc, &from, grammar);
        if let Some(i) = &issue {
            self.select(Pos { story: i.story.clone(), path: i.path.clone(), off: i.start }, Pos { story: i.story.clone(), path: i.path.clone(), off: i.end });
        }
        self.editor_issue = issue;
        self.spell_cache.clear();
    }

    /// Add to Dictionary: the word goes into the custom dictionary file (merged with what other
    /// windows added meanwhile) and is accepted at once in every language.
    fn add_custom_word(&mut self, word: String) {
        self.speller.custom.insert(word.clone());
        if let Some(p) = custom_dic_path() {
            match proofing::add_to_word_list(&p, &[word]) {
                Ok(all) => self.speller.custom.extend(all),
                Err(e) => self.dialog = Dialog::Message(tr("Spelling & Grammar").into(), super::tf("The word couldn't be added to the custom dictionary ({}): {}", &[&p.display().to_string(), &super::i18n::tr_msg(&e.to_string())])),
            }
        }
    }

    /// Handle a References/Review command; returns it back if it isn't one of these.
    pub(super) fn run_refs_review(&mut self, cmd: Cmd) -> Option<Cmd> {
        let fonts = self.fonts.clone();
        match cmd {
            // ------------------------------------------------ table of contents
            Cmd::InsertToc(None) => self.refs_dlg = Some(refs_ui::Dlg::Toc(self.doc.toc_options().unwrap_or_default())),
            Cmd::InsertToc(Some(o)) | Cmd::ApplyToc(o) => {
                let b = self.top_block();
                self.edit_doc("toc", |d| d.insert_toc(b, &o, &fonts));
            }
            Cmd::RemoveToc => {
                self.edit_doc("toc", |d| d.remove_toc());
                self.go(edit::start_of_doc(&self.doc));
            }
            Cmd::UpdateTables => {
                self.edit_doc("update", |d| {
                    d.update_citations();
                    d.update_tables(&fonts);
                });
                let c = edit::clamp(&self.doc, &self.caret);
                self.go(c);
            }
            Cmd::AddText(level) => {
                let (a, b) = self.sel();
                self.edit_doc("format", |d| d.set_outline_level(&a, &b, level));
            }
            // ------------------------------------------------ notes
            Cmd::InsertFootnote | Cmd::InsertEndnote => {
                if self.caret.story != Story::Body {
                    self.dialog = Dialog::Message(tr("Insert Footnote").into(), tr("Notes can only be inserted in the main text.").into());
                } else {
                    let end = matches!(cmd, Cmd::InsertEndnote);
                    let at = self.sel().1;
                    let p = self.edit_doc("note", |d| d.insert_note(&at, end));
                    self.go(p);
                }
            }
            Cmd::NextNote(fwd, endnote) => {
                let refs: Vec<Pos> = references::note_refs(&self.doc).into_iter().filter(|r| r.1 == endnote).map(|r| r.0).collect();
                let here = if self.caret.story == Story::Body { self.caret.clone() } else { edit::start_of_doc(&self.doc) };
                let target = if fwd { refs.iter().find(|p| p.cmp_doc(&here) == std::cmp::Ordering::Greater).or(refs.first()) } else { refs.iter().rev().find(|p| p.cmp_doc(&here) == std::cmp::Ordering::Less).or(refs.last()) };
                if let Some(t) = target.cloned() {
                    self.go(t);
                }
            }
            Cmd::ShowNotes => {
                // From a note's text to its reference, or from a reference to its text.
                match &self.caret.story {
                    Story::Footnote(id) | Story::Endnote(id) => {
                        let end = matches!(self.caret.story, Story::Endnote(_));
                        let id = id.clone();
                        if let Some(r) = references::note_refs(&self.doc).into_iter().find(|r| r.1 == end && r.2 == id) {
                            self.go(Pos { off: r.0.off + 1, ..r.0 });
                        }
                    }
                    _ => {
                        let refs = references::note_refs(&self.doc);
                        let near = refs.iter().find(|r| r.0.path == self.caret.path && (r.0.off + 1 == self.caret.off || r.0.off == self.caret.off)).or_else(|| refs.iter().find(|r| r.0.cmp_doc(&self.caret) != std::cmp::Ordering::Less)).or(refs.first()).cloned();
                        match near {
                            Some((_, end, id)) => {
                                let story = if end { Story::Endnote(id) } else { Story::Footnote(id) };
                                let len = edit::para_len(&self.doc, &story, &[0]);
                                self.go(Pos { story, path: vec![0], off: len });
                            }
                            None => self.dialog = Dialog::Message(tr("Show Notes").into(), tr("This document has no footnotes or endnotes.").into()),
                        }
                    }
                }
            }
            // ------------------------------------------------ citations
            Cmd::InsertCitation(tag) => {
                let at = self.sel().1;
                let p = self.edit_doc("citation", |d| d.insert_citation(&at, &tag));
                self.go(p);
            }
            Cmd::NewSource(then_cite) => self.open_new_source(then_cite),
            Cmd::ManageSources => self.refs_dlg = Some(refs_ui::Dlg::ManageSources { pick: None }),
            Cmd::SaveSource(src, then_cite) => {
                self.edit_doc("source", |d| d.save_source(&src));
                if then_cite {
                    return self.run_refs_review(Cmd::InsertCitation(src.tag));
                }
            }
            Cmd::DeleteSource(tag) => {
                self.edit_doc("source", |d| d.delete_source(&tag));
            }
            Cmd::CitationStyle(i) => {
                self.edit_doc("source", |d| d.set_citation_style(i));
            }
            Cmd::InsertBibliography(heading) => {
                let b = self.top_block() + 1;
                let h = heading.map(|h| tr(h).to_string());
                self.edit_doc("bibliography", |d| d.insert_bibliography(b, h.as_deref()));
            }
            // ------------------------------------------------ captions & cross-references
            Cmd::InsertCaption => self.open_caption(),
            Cmd::ApplyCaption(label, text, above, exclude) => {
                let at = self.caret.clone();
                let p = self.edit_doc("caption", |d| d.insert_caption(&at, &label, &text, above, exclude, &fonts));
                self.go(p);
            }
            Cmd::TableOfFigures => self.refs_dlg = Some(refs_ui::Dlg::TableOfFigures { label: tr("Figure").into() }),
            Cmd::ApplyTableOfFigures(label) => {
                let b = self.top_block();
                self.edit_doc("tof", |d| d.insert_table_of_figures(b, &label, &fonts));
            }
            Cmd::CrossReference => {
                self.refs_dlg = Some(refs_ui::Dlg::CrossRef { kind: references::XrefKind::Heading, label: tr("Figure").into(), show: references::XrefShow::Text, link: true, pick: 0 })
            }
            Cmd::ApplyCrossRef(kind, key, show, link) => {
                let at = self.sel().1;
                let p = self.edit_doc("xref", |d| d.insert_cross_reference(&at, kind, &key, show, link, &fonts));
                self.go(p);
            }
            // ------------------------------------------------ index & authorities
            Cmd::MarkEntry => self.open_mark_entry(),
            Cmd::ApplyMarkEntry(main, sub, all) => {
                let at = self.sel().1;
                let find = if all { Some(main.clone()) } else { None };
                let n = self.edit_doc("index", |d| d.mark_index_entry(&at, &main, &sub, find.as_deref()));
                if all {
                    self.dialog = Dialog::Message(tr("Mark Index Entry").into(), super::tf("{} entries marked.", &[&n]));
                }
            }
            Cmd::InsertIndex => self.refs_dlg = Some(refs_ui::Dlg::Index { columns: 2 }),
            Cmd::ApplyIndex(cols) => {
                let b = self.top_block() + 1;
                self.edit_doc("index", |d| d.insert_index(b, cols, &fonts));
            }
            Cmd::MarkCitation => self.open_mark_citation(),
            Cmd::ApplyMarkCitation(long, short, cat) => {
                let at = self.sel().1;
                self.edit_doc("toa", |d| d.mark_citation(&at, &long, &short, cat));
            }
            Cmd::InsertToa => self.refs_dlg = Some(refs_ui::Dlg::Toa { category: None }),
            Cmd::ApplyToa(cat) => {
                let b = self.top_block();
                self.edit_doc("toa", |d| d.insert_toa(b, cat, &fonts));
            }
            // ------------------------------------------------ links & bookmarks
            Cmd::Link => self.open_link(),
            Cmd::ApplyLink(text, target, editing) => {
                let (a, b) = if editing {
                    match references::hyperlink_at(&self.doc, &self.caret) {
                        Some((_, _, s, e)) => (Pos { off: s, ..self.caret.clone() }, Pos { off: e, ..self.caret.clone() }),
                        None => self.sel(),
                    }
                } else {
                    self.sel()
                };
                let target = match target {
                    LinkTarget::Anchor(a) if a.starts_with("#heading:") => {
                        let path: Vec<usize> = a.trim_start_matches("#heading:").split('.').filter_map(|s| s.parse().ok()).collect();
                        let len = edit::para_len(&self.doc, &Story::Body, &path);
                        let name = self.doc.hidden_bookmark("_Toc", &Pos::body(path.clone(), 0), &Pos::body(path, len));
                        LinkTarget::Anchor(name)
                    }
                    t => t,
                };
                let p = self.edit_doc("link", |d| {
                    if editing {
                        d.remove_hyperlink(&a);
                    }
                    d.insert_hyperlink(&a, &b, &text, &target)
                });
                self.go(p);
            }
            Cmd::RemoveLink => {
                let c = self.caret.clone();
                self.edit_doc("link", |d| d.remove_hyperlink(&c));
            }
            Cmd::Bookmark => self.refs_dlg = Some(refs_ui::Dlg::Bookmark { name: String::new() }),
            Cmd::ApplyBookmark(name) => {
                let (a, b) = self.sel();
                self.edit_doc("bookmark", |d| d.add_bookmark(&name, &a, &b));
            }
            Cmd::DeleteBookmark(name) => {
                self.edit_doc("bookmark", |d| d.delete_bookmark(&name));
            }
            Cmd::GoToBookmark(name) => {
                if let Some((_, p)) = references::bookmarks(&self.doc, true).into_iter().find(|b| b.0 == name) {
                    self.go(p);
                }
            }
            Cmd::GoTo(p) => self.go(p),
            // ------------------------------------------------ proofing
            Cmd::Spelling => {
                self.side = Some(Side::Editor);
                if !self.speller.has_language(&self.caret_lang()) && proofing::available_languages().is_empty() {
                    self.dialog = Dialog::Message(tr("Spelling & Grammar").into(), tr("No spelling dictionaries were found. Install Hunspell dictionaries (or LibreOffice) to check spelling.").into());
                }
                self.next_issue();
            }
            Cmd::SpellChange(word, all) => {
                if let Some(i) = self.editor_issue.clone() {
                    self.checkpoint("spell");
                    if all {
                        // Every occurrence of the misspelling in the body.
                        for path in edit::para_paths(&self.doc.body).into_iter().rev() {
                            let text = edit::para_in(&self.doc.body, &path).map(|p| p.plain_text()).unwrap_or_default();
                            for (s, e, w) in proofing::words(&text).into_iter().rev() {
                                if w == i.word {
                                    let (a, b) = (Pos::body(path.clone(), s), Pos::body(path.clone(), e));
                                    let rpr = edit::para(&self.doc, &b).and_then(|p| p.rpr_at(e));
                                    let at = edit::delete_range(&mut self.doc, &a, &b);
                                    edit::insert_text(&mut self.doc, &at, &word, rpr);
                                }
                            }
                        }
                    } else {
                        let (a, b) = (Pos { story: i.story.clone(), path: i.path.clone(), off: i.start }, Pos { story: i.story.clone(), path: i.path.clone(), off: i.end });
                        let rpr = edit::para(&self.doc, &a).and_then(|p| p.rpr_at(i.start + 1));
                        let at = edit::delete_range(&mut self.doc, &a, &b);
                        let end = edit::insert_text(&mut self.doc, &at, &word, rpr);
                        self.go(end);
                    }
                    self.invalidate();
                    self.next_issue();
                }
            }
            Cmd::SpellIgnore(all) => {
                if let Some(i) = self.editor_issue.clone() {
                    if all {
                        self.speller.ignored.insert(i.word.clone());
                    }
                    let end = Pos { story: i.story.clone(), path: i.path.clone(), off: i.end };
                    self.go(end);
                    self.next_issue();
                }
            }
            Cmd::SpellAdd(word) => {
                self.add_custom_word(word);
                self.spell_cache.clear();
                if self.side == Some(Side::Editor) {
                    self.next_issue();
                }
            }
            Cmd::RecheckDocument => {
                // Ignored words are checked again; the custom dictionary is read again (words
                // added in other windows or copied in from another machine count at once).
                self.speller.recheck();
                self.speller.custom = load_custom_words();
                self.spell_cache.clear();
                self.editor_issue = None;
                if self.side == Some(Side::Editor) {
                    self.next_issue();
                }
            }
            Cmd::Thesaurus => {
                let (a, b) = self.word_range();
                self.thes_word = edit::selected_text(&self.doc, &a, &b).trim().to_string();
                self.side = Some(Side::Thesaurus);
            }
            Cmd::ReplaceWord(w) => {
                let (a, b) = self.word_range();
                let rpr = edit::para(&self.doc, &a).and_then(|p| p.rpr_at(a.off + 1));
                let end = self.edit_doc("type", |d| {
                    let at = edit::delete_range(d, &a, &b);
                    edit::insert_text(d, &at, &w, rpr)
                });
                self.go(end);
            }
            Cmd::ReadAloud => {
                let text = if self.has_sel() {
                    let (a, b) = self.sel();
                    proofing::text_to_read(&self.doc, &a, Some(&b))
                } else {
                    proofing::text_to_read(&self.doc, &Pos { off: 0, ..self.caret.clone() }, None)
                };
                let lang = self.caret_lang();
                review_ui::toggle_read_aloud(self, text, &lang);
            }
            Cmd::Accessibility => {
                self.a11y_version = u64::MAX;
                self.side = Some(Side::Accessibility);
            }
            Cmd::SetAltText(path, off, text) => {
                self.edit_doc("alt", |d| d.set_alt_text(&path, off, &text));
                self.a11y_version = u64::MAX;
            }
            Cmd::LanguageDialog => {
                let no_proof = edit::para(&self.doc, &self.caret).and_then(|p| p.rpr_at(self.caret.off.max(1))).is_some_and(|r| r.child("w:noProof").is_some());
                self.review_dlg = Some(review_ui::Dlg::Language { lang: self.caret_lang(), no_proof });
            }
            Cmd::ApplyLanguage(lang, no_proof) => {
                let (a, b) = if self.has_sel() { self.sel() } else { self.word_range() };
                self.edit_doc("format", |d| d.set_language(&a, &b, &lang, no_proof));
                self.spell_cache.clear();
            }
            // ------------------------------------------------ comments
            Cmd::NewComment => {
                if self.caret.story == Story::Body || matches!(self.caret.story, Story::HeaderFooter(_)) {
                    let (a, b) = self.word_range();
                    let initials = self.settings.user_initials.clone();
                    let id = self.edit_doc("comment", |d| d.add_comment(&a, &b, "", &initials));
                    self.show_comments = true;
                    self.comment_edit = Some((id, String::new()));
                    self.comment_focus = true;
                    self.invalidate();
                }
            }
            Cmd::SetCommentText(id, text) => {
                self.edit_doc("comment", |d| d.set_comment_text(&id, &text));
            }
            Cmd::DeleteComment(id) => {
                let id = id.or_else(|| self.comment_at_caret());
                if let Some(id) = id {
                    self.edit_doc("comment", |d| d.delete_comment(&id));
                    self.comment_edit = None;
                    let c = edit::clamp(&self.doc, &self.caret);
                    self.go(c);
                }
            }
            Cmd::DeleteAllComments => {
                self.edit_doc("comment", |d| d.delete_all_comments());
                self.comment_edit = None;
                let c = edit::clamp(&self.doc, &self.caret);
                self.go(c);
            }
            Cmd::PrevComment | Cmd::NextComment => {
                let anchors = review::comment_anchors(&self.doc);
                let fwd = matches!(cmd, Cmd::NextComment);
                let t = if fwd {
                    anchors.iter().find(|a| a.1.cmp_doc(&self.caret) == std::cmp::Ordering::Greater).or(anchors.first())
                } else {
                    anchors.iter().rev().find(|a| a.1.cmp_doc(&self.caret) == std::cmp::Ordering::Less).or(anchors.last())
                };
                if let Some((_, s, e)) = t.cloned() {
                    self.show_comments = true;
                    self.invalidate();
                    self.select(s, e);
                }
            }
            Cmd::GoToComment(id) => {
                if let Some((_, s, e)) = review::comment_anchors(&self.doc).into_iter().find(|a| a.0 == id) {
                    self.select(s, e);
                }
            }
            Cmd::ToggleComments => {
                self.show_comments = !self.show_comments;
                self.invalidate();
            }
            // ------------------------------------------------ tracking
            Cmd::TrackChanges(on) => {
                self.edit_doc("track", |d| d.set_track_revisions(on));
            }
            Cmd::SetMarkup(m) => {
                self.markup = m;
                self.invalidate();
            }
            Cmd::ReviewingPane => self.side = if self.side == Some(Side::Reviewing) { None } else { Some(Side::Reviewing) },
            Cmd::Resolve(accept, how) => match how {
                0 | 1 => {
                    let target = if self.has_sel() { None } else { review::revision_at(&self.doc, &self.caret).or_else(|| review::next_revision(&self.doc, &self.caret, true)) };
                    if self.has_sel() {
                        let (a, b) = self.sel();
                        self.edit_doc("review", |d| d.resolve_range(&a, &b, accept));
                    } else if let Some(r) = target {
                        self.edit_doc("review", |d| d.resolve_one(&r, accept));
                        let c = Pos { story: r.story.clone(), path: r.path.clone(), off: r.off };
                        self.go(c);
                    }
                    if how == 0 {
                        return self.run_refs_review(Cmd::NextChange(true));
                    }
                }
                _ => {
                    self.edit_doc("review", |d| {
                        d.resolve_all(accept);
                        if how == 3 {
                            d.set_track_revisions(false);
                        }
                    });
                    let c = edit::clamp(&self.doc, &self.caret);
                    self.go(c);
                }
            },
            Cmd::ResolveOne(r, accept) => {
                self.edit_doc("review", |d| d.resolve_one(&r, accept));
                let c = edit::clamp(&self.doc, &self.caret);
                self.go(c);
            }
            Cmd::NextChange(fwd) => match review::next_revision(&self.doc, &self.caret, fwd) {
                Some(r) => {
                    let len = r.text.chars().count();
                    let start = Pos { story: r.story.clone(), path: r.path.clone(), off: r.off };
                    let end = if matches!(r.kind, review::RevKind::Insert | review::RevKind::Format) { Pos { off: r.off + len, ..start.clone() } } else { start.clone() };
                    self.select(start, end);
                }
                None => self.dialog = Dialog::Message(tr("Track Changes").into(), tr("The document contains no tracked changes.").into()),
            },
            Cmd::CompareDialog => {
                self.review_dlg = Some(review_ui::Dlg::Compare { original: self.doc.path.clone(), revised: None, author: self.settings.user_name.clone() });
            }
            Cmd::ApplyCompare(orig, rev, author) => match (Document::open(&orig), Document::open(&rev)) {
                (Ok(a), Ok(b)) => {
                    let result = review::compare(&a, &b, &author);
                    self.doc = result;
                    self.doc.author = self.settings.user_name.clone();
                    self.modified = true;
                    self.markup = rusty_document_writer::layout::Markup::All;
                    self.side = Some(Side::Reviewing);
                    self.caret = edit::start_of_doc(&self.doc);
                    self.anchor = self.caret.clone();
                    self.invalidate();
                }
                (Err(e), _) | (_, Err(e)) => self.dialog = Dialog::Message(tr("Couldn't open the document").into(), e),
            },
            Cmd::ProtectDialog => {
                self.review_dlg = Some(if self.doc.settings.protection.is_some() {
                    review_ui::Dlg::Unprotect { password: String::new(), wrong: false }
                } else {
                    review_ui::Dlg::Protect { mode: "readOnly".into(), password: String::new(), confirm: String::new() }
                });
            }
            Cmd::ApplyProtection(p) => {
                self.edit_doc("protect", |d| d.set_protection(p.as_ref().map(|(m, pw)| (m.as_str(), pw.as_str()))));
            }
            other => return Some(other),
        }
        None
    }

    /// The comment whose range holds the caret.
    pub fn comment_at_caret(&self) -> Option<String> {
        review::comment_anchors(&self.doc)
            .into_iter()
            .filter(|(_, s, e)| s.story == self.caret.story && s.cmp_doc(&self.caret) != std::cmp::Ordering::Greater && e.cmp_doc(&self.caret) != std::cmp::Ordering::Less)
            .map(|(id, ..)| id)
            .last()
            .or_else(|| self.comment_edit.as_ref().map(|c| c.0.clone()))
    }
}

/// The user's custom dictionary (one word per line).
pub fn custom_dic_path() -> Option<std::path::PathBuf> {
    std::env::var("LOCALAPPDATA").or_else(|_| std::env::var("HOME")).ok().map(|b| std::path::PathBuf::from(b).join("RustyDocumentWriter").join("custom.dic"))
}

pub fn load_custom_words() -> std::collections::HashSet<String> {
    custom_dic_path().map(|p| proofing::read_word_list(&p)).unwrap_or_default()
}
