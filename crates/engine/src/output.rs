//! A document for output (StarDocs card 648): a copy without the open suggestions. Every PDF is
//! made from it, so a page never holds something nobody agreed to yet. The document itself, its
//! caret and its undo history are never touched, and an error means nothing is printed.

use std::collections::HashMap;
use std::sync::Arc;

use wordcraft_doc::{Block, Blocks, Document, Pos, StoryRef};
use wordcraft_layout::ViewMode;

use crate::cmd::references::FieldCode;
use crate::cmd::{citations, references, review};
use crate::{CmdError, Session};

impl Session {
    /// This document, caret and settings as a session of its own to print from: suggestions
    /// refused, contents lists and page references right again, and with `update_fields` every
    /// other field too.
    pub fn for_output(&self, update_fields: bool) -> Result<Session, CmdError> {
        let mut copy = self.copy_of(self.doc.clone());
        copy.bib_style.clone_from(&self.bib_style);
        copy.page_hint = self.page_hint;
        // Read in the view the lists were made in.
        let lists = if update_fields { Vec::new() } else { copy.lists()? };
        // Page numbers are looked up in the layout of the printed page, not of this view.
        copy.view.mode = ViewMode::Print;
        copy.view.read_mode = false;
        copy.view.marks = false;
        copy.view.field_codes = false;
        copy.view.show_markup = false;
        copy.view.proofing = false;
        copy.prefs.marks.hidden = false;
        copy.settle(update_fields, lists)?;
        Ok(copy)
    }

    /// The contents list and the other lists made from the text, each with what the document would
    /// be with that one rebuilt while the suggestions are still in it. Nothing without suggestions.
    fn lists(&self) -> Result<Vec<(List, Document)>, CmdError> {
        if self.doc.revisions.is_empty() {
            return Ok(Vec::new());
        }
        let all = std::iter::once(List::Contents).chain(citations::text_lists(self).into_iter().map(List::Other));
        all.map(|list| {
            let mut fresh = self.copy_of(self.doc.clone());
            fresh.doc.settings.track_changes = false;
            list.rebuild(&mut fresh)?;
            Ok((list, fresh.doc))
        })
        .collect()
    }

    /// Bring `list` up to date after the refusal when it showed the suggestions: it was up to date
    /// with them (`fresh`; `old` is the document then), or it has a line only they explain. One
    /// changed by hand, or made for a part of the document (`\b`), stays as it stands.
    fn settle_list(&mut self, list: &List, fresh: &Document, old: &Document) -> Result<(), CmdError> {
        let up_to_date = words(old) == words(fresh);
        if !up_to_date && list.of_a_part(self) {
            return Ok(());
        }
        let (doc, sel) = (self.doc.clone(), self.sel.clone());
        list.rebuild(self)?;
        if !up_to_date {
            let (had, now) = (citations::list_lines(&doc), citations::list_lines(&self.doc));
            if !citations::list_lines(fresh).iter().any(|line| had.contains(line) && !now.contains(line)) {
                (self.doc, self.sel) = (doc, sel);
                self.touch();
            }
        }
        Ok(())
    }

    fn settle(&mut self, update_fields: bool, lists: Vec<(List, Document)>) -> Result<(), CmdError> {
        let old = self.doc.clone();
        let refused = review::refuse_all(self)?;
        // What is brought up to date below must not become a suggestion itself.
        self.doc.settings.track_changes = false;
        let before = self.doc.body.clone();
        if update_fields {
            references::update_fields_in(self, true)?;
        } else if refused {
            for (list, fresh) in &lists {
                self.settle_list(list, fresh, &old)?;
            }
            references::update_page_refs(self)?;
        }
        for end in [&mut self.sel.anchor, &mut self.sel.focus] {
            follow(&before, &self.doc.body, end);
        }
        self.clamp_selection();
        Ok(())
    }
}

/// A list made from the text.
enum List {
    Contents,
    /// Of figures, an index: its field code.
    Other(String),
}

impl List {
    fn rebuild(&self, s: &mut Session) -> Result<(), CmdError> {
        match self {
            List::Contents => references::update_toc(s),
            List::Other(instr) => citations::update_list(s, instr),
        }
    }

    fn of_a_part(&self, s: &Session) -> bool {
        let code = match self {
            List::Contents => references::toc_code(s),
            List::Other(instr) => Some(instr.clone()),
        };
        code.is_some_and(|c| FieldCode::parse(&c).has('b'))
    }
}

/// The words of the main text, however a list is held in it.
fn words(doc: &Document) -> String {
    doc.body.iter().filter_map(|b| b.as_para()).flat_map(|p| p.plain_text().chars().filter(|c| !c.is_whitespace()).collect::<Vec<_>>()).collect()
}

/// `doc` as [`Session::for_output`] prints it, for what has no session at hand; `None` when there
/// are no suggestions.
pub(crate) fn without_suggestions(doc: &Document) -> Result<Option<Document>, CmdError> {
    if doc.revisions.is_empty() {
        return Ok(None);
    }
    Session::new(doc.clone()).for_output(false).map(|s| Some(s.doc))
}

/// Move `pos` along when a list before it got more or fewer lines: by the nearest block that is
/// still the same one.
fn follow(before: &Blocks, after: &Blocks, pos: &mut Pos) {
    let Some(at) = pos.path.0.first().map(|i| *i as usize).filter(|_| pos.story == StoryRef::Body) else { return };
    let same = |a: Option<&Arc<Block>>, b: Option<&Arc<Block>>| matches!((a, b), (Some(a), Some(b)) if Arc::ptr_eq(a, b));
    if before.len() == after.len() || same(before.get(at), after.get(at)) {
        return;
    }
    let places: HashMap<*const Block, usize> = after.iter().enumerate().map(|(i, b)| (Arc::as_ptr(b), i)).collect();
    let found = |i: usize| before.get(i).and_then(|b| places.get(&Arc::as_ptr(b))).copied();
    let now = (0..before.len()).find_map(|k| {
        let below = found(at + k).map(|i| i.saturating_sub(k));
        below.or_else(|| at.checked_sub(k).and_then(found).map(|i| i + k))
    });
    if let Some(i) = now {
        pos.path.0[0] = i.min(after.len().saturating_sub(1)) as u32;
    }
}
