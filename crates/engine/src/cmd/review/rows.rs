//! Table rows added or deleted as a suggestion (`RowProps::ins` / `del`, StarDocs card 648).
//!
//! A row's mark speaks of the row only; its text has marks of its own and is settled first. The
//! mark is settled with the text its own author suggested in the row: the first of it that stays
//! keeps the row, and when all of it went the row goes too. A selection over the whole row, or
//! settling everything, settles the mark as well. Only a row with nothing left in it goes: words
//! nobody suggested, or somebody else's open suggestion, keep it as an ordinary row, so no text
//! goes unseen.
//!
//! The price: when that other suggestion is refused later, an empty row stays, which settling all
//! at once would have taken away. The file has no place to say that a row is waiting.

use std::collections::{BTreeMap, BTreeSet};

use wordcraft_doc::para::{InlineObject, OBJ};
use wordcraft_doc::{Block, Document, Paragraph, Path, Pos, Row, StoryRef};

use super::refuse::is_anchor;
use crate::{CmdError, Session};

/// What is being settled, for the rows around it.
pub(crate) enum Settling {
    /// Every suggestion there is.
    All { accept: bool },
    /// Some text, in the marked rows given here.
    Some { accept: bool, rows: BTreeMap<Path, Touched> },
}

/// Who added and who deleted the settled text in one row.
#[derive(Default)]
pub(crate) struct Touched {
    ins_by: BTreeSet<String>,
    del_by: BTreeSet<String>,
}

impl Touched {
    fn add(&mut self, doc: &Document, ins: Option<u32>, del: Option<u32>) {
        self.ins_by.extend(ins.map(|r| author(doc, r)));
        self.del_by.extend(del.map(|r| author(doc, r)));
    }
}

impl Settling {
    pub(crate) fn some(accept: bool) -> Settling {
        Settling::Some { accept, rows: BTreeMap::new() }
    }

    /// Text at `path` with these marks is about to be settled. Call it for all of the text before
    /// the first change to the document.
    pub(crate) fn touch(&mut self, doc: &Document, story: StoryRef, path: &Path, ins: Option<u32>, del: Option<u32>) {
        let Settling::Some { rows, .. } = self else { return };
        for row in rows_around(path).filter(|r| row_at(doc, story, r).is_some_and(|r| r.props.is_marked())) {
            rows.entry(row).or_default().add(doc, ins, del);
        }
    }

    /// The selection `a..b` is about to be settled: the rows it has from the first letter to the
    /// last are settled with it. Returns whether it ends with such a row.
    pub(super) fn cover(&mut self, doc: &Document, a: &Pos, b: &Pos) -> bool {
        let Settling::Some { rows, .. } = self else { return false };
        let mut ends = false;
        for path in doc.paths_between(a, b).iter().flat_map(rows_around) {
            let Some(row) = row_at(doc, a.story, &path) else { continue };
            let at = |cell: usize, block: usize| Path(path.0.iter().copied().chain([cell as u32, block as u32]).collect());
            let Some(cell) = row.cells.last() else { continue };
            let last = at(row.cells.len() - 1, cell.blocks.len().saturating_sub(1));
            let len = doc.para(a.story, &last).map_or(0, Paragraph::len);
            if (&a.path, a.off) <= (&at(0, 0), 0) && (&b.path, b.off) >= (&last, len) {
                ends |= b.path == last;
                rows.entry(path).or_default().add(doc, row.props.ins, row.props.del);
            }
        }
        ends
    }

    /// The text at `path` is settled, and `next` comes next (from the end of the text back, so
    /// that every place still to come stays right). Settles the rows this was the last of, inner
    /// tables first. Returns the rows and tables that went, in that order.
    pub(crate) fn settled(&self, s: &mut Session, story: StoryRef, path: &Path, next: Option<&Path>) -> Result<Vec<Path>, CmdError> {
        let mut gone = Vec::new();
        for row in rows_around(path) {
            if next.is_some_and(|n| n.0.starts_with(&row.0)) {
                break;
            }
            if self.goes(&mut s.doc, story, &row)? {
                gone.push(remove_row(s, story, &row)?);
            }
        }
        Ok(gone)
    }

    /// Whether the row goes now; when it stays, its marks are what is still open of them.
    fn goes(&self, doc: &mut Document, story: StoryRef, path: &Path) -> Result<bool, CmdError> {
        let Some(row) = row_at(doc, story, path).filter(|r| r.props.is_marked()) else { return Ok(false) };
        let (ins, del) = (row.props.ins, row.props.del);
        let left = Left::of(doc, row);
        let (accept, added, deleted) = match self {
            Settling::All { accept } => (*accept, ins.is_some(), del.is_some()),
            Settling::Some { accept, rows } => {
                let Some(t) = rows.get(path) else { return Ok(false) };
                // What stays settles the mark at once; what goes, with the last of it.
                let done = |rev: Option<u32>, by: &BTreeSet<String>, stays: bool, open: &BTreeSet<String>| {
                    rev.map(|r| author(doc, r)).is_some_and(|a| by.contains(&a) && (stays || !open.contains(&a)))
                };
                (*accept, done(ins, &t.ins_by, *accept, &left.open.ins_by), done(del, &t.del_by, !*accept, &left.open.del_by))
            }
        };
        if (if accept { deleted } else { added }) && left.is_nothing() {
            return Ok(true);
        }
        let table = Path(path.0[..path.0.len() - 1].to_vec());
        if let Some(row) = doc.table_mut(story, &table)?.rows.get_mut(path.last()) {
            (row.props.ins, row.props.del) = (ins.filter(|_| !added), del.filter(|_| !deleted));
        }
        Ok(false)
    }
}

/// Take out the row at `path`, or the whole table when it has no other. A comment on nothing but
/// what was in it goes too; one that began or ended there does so at the nearest text before the
/// row (or at the start of the text). Returns the path of what went.
pub(crate) fn remove_row(s: &mut Session, story: StoryRef, path: &Path) -> Result<Path, CmdError> {
    let comments: BTreeSet<u32> = if s.doc.comments.is_empty() { BTreeSet::new() } else { comments_in(&s.doc, story, path) };
    let table = Path(path.0[..path.0.len() - 1].to_vec());
    let t = s.doc.table_mut(story, &table)?;
    let gone = if t.rows.len() > 1 {
        t.delete_row(path.last());
        path.clone()
    } else {
        s.doc.remove_block(story, &table)?;
        table
    };
    if !comments.is_empty() {
        let before = s.doc.para_paths(story).into_iter().rfind(|p| *p < gone);
        let at = before.map_or_else(|| s.doc.start_of(story), |path| Pos { story, off: s.doc.para(story, &path).map_or(0, Paragraph::len), path });
        super::drop_emptied_comments(s, &comments, at)?;
    }
    Ok(gone)
}

/// The comments that begin or end in the row at `path`.
fn comments_in(doc: &Document, story: StoryRef, path: &Path) -> BTreeSet<u32> {
    let paras = doc.para_paths(story).into_iter().filter(|p| p.0.starts_with(&path.0));
    paras
        .filter_map(|p| doc.para(story, &p))
        .flat_map(|p| &p.objects)
        .filter_map(|o| match o {
            InlineObject::CommentStart { id } | InlineObject::CommentEnd { id } => Some(*id),
            _ => None,
        })
        .collect()
}

/// What a row holds.
#[derive(Default)]
struct Left {
    /// Words, a picture, a note or a table that nobody suggested.
    words: bool,
    /// What is still suggested, and by whom.
    open: Touched,
}

impl Left {
    fn is_nothing(&self) -> bool {
        !self.words && self.open.ins_by.is_empty() && self.open.del_by.is_empty()
    }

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
        self.open.add(doc, ins, del);
        self.words |= any && ins.is_none() && del.is_none();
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
