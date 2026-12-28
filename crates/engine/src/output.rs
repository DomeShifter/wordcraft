//! A document for output (StarDocs card 648): a copy without the open suggestions. Every PDF is
//! made from it, so a page never holds something nobody agreed to yet. The document itself, its
//! caret and its undo history are never touched, and an error means nothing is printed.

use std::collections::HashMap;
use std::sync::Arc;

use wordcraft_doc::{Block, Blocks, Document, Pos, StoryRef};
use wordcraft_layout::ViewMode;

use crate::cmd::{citations, references, review};
use crate::{CmdError, Session};

impl Session {
    /// This document, caret and settings as a session of its own to print from: suggestions
    /// refused, every list made from the text made again from what is left, page references right
    /// again, and with `update_fields` every other field too.
    pub fn for_output(&self, update_fields: bool) -> Result<Session, CmdError> {
        let mut copy = self.copy_of(self.doc.clone());
        copy.bib_style.clone_from(&self.bib_style);
        copy.page_hint = self.page_hint;
        // Page numbers are looked up in the layout of the printed page, not of this view.
        copy.view.mode = ViewMode::Print;
        copy.view.read_mode = false;
        copy.view.marks = false;
        copy.view.field_codes = false;
        copy.view.show_markup = false;
        copy.view.proofing = false;
        copy.prefs.marks.hidden = false;
        copy.settle(update_fields)?;
        Ok(copy)
    }

    fn settle(&mut self, update_fields: bool) -> Result<(), CmdError> {
        // A list doesn't say which of its lines came from a suggestion, and the suggestion may read
        // differently by now, or be gone. So all are made again, also one changed by hand.
        let suggestions = !self.doc.revisions.is_empty();
        review::refuse_all(self)?;
        // What is brought up to date below must not become a suggestion itself.
        self.doc.settings.track_changes = false;
        let before = self.doc.body.clone();
        if update_fields {
            references::update_fields_in(self, true)?;
        } else if suggestions {
            citations::update_lists(self)?;
            references::update_toc(self)?;
            references::update_page_refs(self)?;
        }
        for end in [&mut self.sel.anchor, &mut self.sel.focus] {
            follow(&before, &self.doc.body, end);
        }
        self.clamp_selection();
        Ok(())
    }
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
