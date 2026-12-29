//! Table rows added or deleted as a suggestion (`RowProps::ins` / `del`, StarDocs card 648).
//!
//! A row's mark speaks of the row only; its text has marks of its own and is settled first. Then
//! the row goes with nothing left in it: a row that still holds somebody's open suggestion waits,
//! mark and all, and words nobody suggested keep their row, without its mark. So no text goes
//! unseen, and settling the cards one by one ends as settling all of them at once.

use std::collections::{BTreeMap, BTreeSet};

use wordcraft_doc::para::OBJ;
use wordcraft_doc::{Block, Document, Paragraph, Path, Row, StoryRef};

use super::refuse::is_anchor;
use crate::{CmdError, Session};

/// What is being settled, for the rows around it.
pub(super) enum Settling {
    /// Every suggestion there is.
    All { accept: bool },
    /// Some text, in the marked rows given here.
    Some { accept: bool, rows: BTreeMap<Path, Touched> },
}

/// The settled text in one row: who added and who deleted it.
#[derive(Default)]
pub(super) struct Touched {
    ins_by: BTreeSet<String>,
    del_by: BTreeSet<String>,
    /// There were words nobody suggested. A row that waits has none, so this one doesn't.
    had_words: bool,
}

impl Settling {
    pub(super) fn some(accept: bool) -> Settling {
        Settling::Some { accept, rows: BTreeMap::new() }
    }

    /// Text at `path` with these marks is about to be settled. Call it for all of the text before
    /// the first change to the document.
    pub(super) fn touch(&mut self, doc: &Document, story: StoryRef, path: &Path, ins: Option<u32>, del: Option<u32>) {
        let Settling::Some { rows, .. } = self else { return };
        for row_path in rows_around(path) {
            let Some(row) = row_at(doc, story, &row_path).filter(|r| r.props.is_marked()) else { continue };
            let t = rows.entry(row_path).or_insert_with(|| Touched { had_words: Left::of(doc, row).words, ..Default::default() });
            t.ins_by.extend(ins.map(|r| author(doc, r)));
            t.del_by.extend(del.map(|r| author(doc, r)));
        }
    }

    /// The text at `path` is settled, and `next` comes next (from the end of the text back, so
    /// that every place still to come stays right). Settles the rows this was the last of, inner
    /// tables first. Returns the rows and tables that went, in that order.
    pub(super) fn settled(&self, s: &mut Session, story: StoryRef, path: &Path, next: Option<&Path>) -> Result<Vec<Path>, CmdError> {
        let mut gone = Vec::new();
        for row in rows_around(path) {
            if next.is_some_and(|n| n.0.starts_with(&row.0)) {
                break;
            }
            if !self.goes(&mut s.doc, story, &row)? {
                continue;
            }
            let table = Path(row.0[..row.0.len() - 1].to_vec());
            let t = s.doc.table_mut(story, &table)?;
            if t.rows.len() > 1 {
                t.delete_row(row.last());
                gone.push(row);
            } else {
                s.doc.remove_block(story, &table)?;
                gone.push(table);
            }
        }
        Ok(gone)
    }

    /// Whether the row goes now; when it stays, its marks are what is still open of them.
    fn goes(&self, doc: &mut Document, story: StoryRef, path: &Path) -> Result<bool, CmdError> {
        let Some(row) = row_at(doc, story, path).filter(|r| r.props.is_marked()) else { return Ok(false) };
        let (ins, del) = (row.props.ins, row.props.del);
        let left = Left::of(doc, row);
        let (should_go, open) = match self {
            Settling::All { accept } => (if *accept { del.is_some() } else { ins.is_some() }, (None, None)),
            Settling::Some { accept, rows } => {
                let Some(t) = rows.get(path) else { return Ok(false) };
                let ours = |rev: Option<u32>, by: &BTreeSet<String>| rev.is_some_and(|r| by.contains(&author(doc, r)));
                let (added, deleted) = (ours(ins, &t.ins_by), ours(del, &t.del_by));
                let open = (ins.filter(|_| !added), del.filter(|_| !deleted));
                // A mark that isn't settled now, but whose author has nothing open in the row any
                // more, was settled before and waited for the text that is settled now.
                let done = |rev: Option<u32>, by: &BTreeSet<String>| rev.is_none_or(|r| !by.contains(&author(doc, r)));
                let waited = !t.had_words && open != (None, None) && done(open.0, &left.ins_by) && done(open.1, &left.del_by);
                let refused = deleted && !accept;
                let goes = if *accept { deleted } else { added };
                (goes || (waited && !refused), open)
            }
        };
        let (ins, del) = match (should_go, left.words, left.open) {
            (true, false, false) => return Ok(true),
            (true, false, true) => return Ok(false),
            (true, true, _) => (None, None),
            (false, ..) => open,
        };
        let table = Path(path.0[..path.0.len() - 1].to_vec());
        if let Some(row) = doc.table_mut(story, &table)?.rows.get_mut(path.last()) {
            (row.props.ins, row.props.del) = (ins, del);
        }
        Ok(false)
    }
}

/// What a row holds.
#[derive(Default)]
struct Left {
    /// Words, a picture, a note or a table that nobody suggested.
    words: bool,
    /// Something suggested, and by whom.
    open: bool,
    ins_by: BTreeSet<String>,
    del_by: BTreeSet<String>,
}

impl Left {
    fn of(doc: &Document, row: &Row) -> Left {
        let mut left = Left::default();
        let mut rows = vec![row];
        while let Some(row) = rows.pop() {
            for b in row.cells.iter().flat_map(|c| &c.blocks) {
                match &**b {
                    Block::Para(p) => left.para(doc, p),
                    Block::Table(t) => {
                        for row in &t.rows {
                            left.add(doc, row.props.ins, row.props.del, true);
                            rows.push(row);
                        }
                    }
                }
            }
        }
        left
    }

    fn para(&mut self, doc: &Document, p: &Paragraph) {
        for (r, c) in p.run_ranges() {
            let start = r.start;
            let any = p.text.get(r).unwrap_or("").char_indices().any(|(i, ch)| match ch {
                OBJ => p.object_at(start + i).is_some_and(|o| !is_anchor(o)),
                ch => !ch.is_whitespace(),
            });
            self.add(doc, c.ins, c.del, any);
        }
        self.add(doc, p.mark.ins, p.mark.del, false);
    }

    fn add(&mut self, doc: &Document, ins: Option<u32>, del: Option<u32>, any: bool) {
        self.ins_by.extend(ins.map(|r| author(doc, r)));
        self.del_by.extend(del.map(|r| author(doc, r)));
        let marked = ins.is_some() || del.is_some();
        self.open |= marked;
        self.words |= any && !marked;
    }
}

fn author(doc: &Document, rev: u32) -> String {
    doc.revisions.get(rev as usize).map(|r| r.author.clone()).unwrap_or_default()
}

/// The rows the paragraph at `path` is in, the innermost first (see [`Path`]).
fn rows_around(path: &Path) -> impl Iterator<Item = Path> + '_ {
    (1..path.0.len()).step_by(3).rev().map(|at| Path(path.0[..=at].to_vec()))
}

pub(super) fn row_at<'a>(doc: &'a Document, story: StoryRef, path: &Path) -> Option<&'a Row> {
    let (row, table) = path.0.split_last()?;
    doc.table(story, &Path(table.to_vec()))?.rows.get(*row as usize)
}
