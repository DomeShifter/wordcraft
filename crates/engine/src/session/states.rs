//! One change to a document and to every undo and redo step together (StarDocs card 495): a
//! comment somebody else added goes into all of them, so that Undo can't take it away again.
use super::doc_state::{ColumnBlock, Selection, Undo};
use super::{Arc, Document, Pos, Session};

impl Session {
    /// Changes the document in every state it can be in here: the undo steps (oldest first), the
    /// document shown, the redo steps (the next one first). `rewrite` gets them in that order, with
    /// the place of the one shown, and gives each one's new document; `moved(old, new, place)` says
    /// where a place of an old document is in its new one, for the caret and all else that points
    /// into the text.
    ///
    /// All or none: when `rewrite` refuses, or gives another number of documents, nothing is
    /// changed (`Ok(false)` for the number). It is no undo step of its own and leaves an open
    /// typing group open. The caller answers for what it changes: Undo shows it as it is given here.
    pub fn rewrite_states<E>(
        &mut self,
        rewrite: impl FnOnce(&[&Document], usize) -> Result<Vec<Document>, E>,
        moved: impl Fn(&Document, &Document, &Pos) -> Pos,
    ) -> Result<bool, E> {
        let at = self.history.len();
        let old: Vec<&Document> =
            self.history.iter().map(|u| &u.doc).chain(std::iter::once(&self.doc)).chain(self.redo.iter().rev().map(|u| &u.doc)).collect();
        let count = old.len();
        let new = rewrite(&old, at)?;
        if new.len() != count {
            return Ok(false);
        }
        let mut new = new.into_iter();
        let step = |u: &Arc<Undo>, doc: Document| {
            let to = |p: &Pos| moved(&u.doc, &doc, p);
            let (sel, column) = (moved_sel(&u.sel, &to), u.column.as_ref().map(|c| moved_column(c, &to)));
            Arc::new(Undo { label: u.label.clone(), sel, pending: u.pending.clone(), column, doc, stopped_tracking: u.stopped_tracking })
        };
        let history: Vec<Arc<Undo>> = self.history.iter().zip(new.by_ref()).map(|(u, d)| step(u, d)).collect();
        let Some(doc) = new.next() else { return Ok(false) };
        let mut redo: Vec<Arc<Undo>> = self.redo.iter().rev().zip(new).map(|(u, d)| step(u, d)).collect();
        redo.reverse();
        self.history = history;
        self.redo = redo;
        let before = std::mem::replace(&mut self.doc, doc);
        let to = |p: &Pos| moved(&before, &self.doc, p);
        self.sel = moved_sel(&self.sel, &to);
        self.column = self.column.as_ref().map(|c| moved_column(c, &to));
        self.also_selected = self.also_selected.iter().map(to).collect();
        self.edit_marks = self.edit_marks.iter().map(to).collect();
        self.hf_return = self.hf_return.as_ref().map(|s| moved_sel(s, &to));
        self.ime_text_join = self.ime_text_join.as_ref().map(|s| moved_sel(s, &to));
        self.find.anchor = self.find.anchor.as_ref().map(to);
        if let Some(w) = &mut self.widened {
            (w.sel, w.ends) = (moved_sel(&w.sel, &to), moved_sel(&w.ends, &to));
        }
        if let Some(m) = &mut self.math {
            m.at = to(&m.at);
        }
        if let Some(t) = &mut self.typing {
            let off = |off: usize| to(&Pos { off, ..t.at.clone() }).off;
            (t.start, t.end) = (off(t.start), off(t.end));
            t.at = to(&t.at);
        }
        self.touch();
        Ok(true)
    }

    /// The comments the last Cut took out with their text, which a Paste would put back as they
    /// were then.
    pub fn cut_comments(&self) -> Vec<u32> {
        self.clip_comments.as_ref().map(|c| c.ids()).unwrap_or_default()
    }

    /// Every comment number in use: in the document, and in what Undo, Redo and Paste can bring back.
    pub(crate) fn comment_ids_in_use(&self) -> std::collections::BTreeSet<u32> {
        let steps = self.history.iter().chain(&self.redo).flat_map(|u| u.doc.comments.keys());
        self.doc.comments.keys().chain(steps).copied().chain(self.cut_comments()).collect()
    }
}

fn moved_sel(sel: &Selection, to: &impl Fn(&Pos) -> Pos) -> Selection {
    Selection { anchor: to(&sel.anchor), focus: to(&sel.focus) }
}

fn moved_column(c: &ColumnBlock, to: &impl Fn(&Pos) -> Pos) -> ColumnBlock {
    ColumnBlock { sel: moved_sel(&c.sel, to), segments: c.segments.iter().map(|(a, b)| (to(a), to(b))).collect(), ..c.clone() }
}

#[cfg(test)]
#[path = "states_tests.rs"]
mod tests;
