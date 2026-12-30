//! Table rows added or deleted as a suggestion (`RowProps::ins` / `del`, StarDocs card 648).
//!
//! A row's mark speaks of the row only; its text has marks of its own and is settled first. The
//! mark is settled with the text its own author suggested in the row: the first of it that stays
//! keeps the row, and when all of it went the row goes too. A selection over the whole row, or
//! settling everything, settles the mark as well. Only a row with nothing left in it goes: words
//! nobody suggested, or somebody else's open suggestion, keep it as an ordinary row, so no text
//! goes unseen. An added row whose last words go with somebody's accepted deletion goes with them.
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
        // An addition that lost its last words to an accepted deletion, after the rest of it was
        // refused, has no card left to settle it by.
        let emptied = ins.is_some() && matches!(self, Settling::Some { rows, .. } if rows.get(path).is_some_and(|t| !t.del_by.is_empty()));
        if (if accept { deleted || emptied } else { added }) && left.is_nothing() {
            return Ok(true);
        }
        let table = Path(path.0[..path.0.len() - 1].to_vec());
        if let Some(row) = doc.table_mut(story, &table)?.rows.get_mut(path.last()) {
            (row.props.ins, row.props.del) = (ins.filter(|_| !added), del.filter(|_| !deleted));
        }
        Ok(false)
    }
}

/// Accept or reject the mark of revision `rev` on the row at `path`, and nothing in it: a row that
/// should go stays as an ordinary row while something is left in it.
pub(super) fn settle_mark(s: &mut Session, story: StoryRef, path: &Path, rev: u32, accept: bool) -> Result<(), CmdError> {
    let Some(row) = row_at(&s.doc, story, path) else { return Ok(()) };
    let ours = |r: Option<u32>| r.filter(|r| *r == rev);
    let mut touched = Touched::default();
    touched.add(&s.doc, ours(row.props.ins), ours(row.props.del));
    let settling = Settling::Some { accept, rows: BTreeMap::from([(path.clone(), touched)]) };
    if settling.goes(&mut s.doc, story, path)? {
        remove_row(s, story, path)?;
    }
    Ok(())
}

/// Take out the row at `path`, or the whole table when it has no other. A comment on nothing but
/// what was in it goes too; one that began or ended there does so at the nearest text before the
/// row (or at the start of the text). Returns the path of what went.
pub(crate) fn remove_row(s: &mut Session, story: StoryRef, path: &Path) -> Result<Path, CmdError> {
    let table = Path(path.0[..path.0.len() - 1].to_vec());
    if s.doc.table(story, &table).is_none_or(|t| t.rows.len() <= 1) {
        remove_table(s, story, &table)?;
        return Ok(table);
    }
    let comments = comments_in(&s.doc, story, path);
    s.doc.table_mut(story, &table)?.delete_row(path.last());
    mend_comments(s, story, &comments, path)?;
    Ok(path.clone())
}

/// Take out the whole table at `path`, with its comments as [`remove_row`] does.
pub(crate) fn remove_table(s: &mut Session, story: StoryRef, path: &Path) -> Result<(), CmdError> {
    let comments = comments_in(&s.doc, story, path);
    s.doc.remove_block(story, path)?;
    mend_comments(s, story, &comments, path)
}

/// The comments that began or ended in what went from `gone`: see [`remove_row`].
fn mend_comments(s: &mut Session, story: StoryRef, comments: &BTreeSet<u32>, gone: &Path) -> Result<(), CmdError> {
    if !comments.is_empty() {
        let before = s.doc.para_paths(story).into_iter().rfind(|p| p < gone);
        let at = before.map_or_else(|| s.doc.start_of(story), |path| Pos { story, off: s.doc.para(story, &path).map_or(0, Paragraph::len), path });
        super::drop_emptied_comments(s, comments, at)?;
    }
    Ok(())
}

/// The comments that begin or end in the row or table at `path`.
fn comments_in(doc: &Document, story: StoryRef, path: &Path) -> BTreeSet<u32> {
    if doc.comments.is_empty() {
        return BTreeSet::new();
    }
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

/// Whether the row at `path` is `who`'s own suggestion with everything in it: the text, the ends of
/// the cells, the rows of inner tables. Somebody else's deletion of any of it doesn't change that.
pub(crate) fn is_own_row(doc: &Document, story: StoryRef, path: &Path, who: &str) -> bool {
    row_at(doc, story, path).is_some_and(|row| {
        let left = Left::of(doc, row);
        row.props.ins.is_some_and(|r| author(doc, r) == who) && !left.old && left.open.ins_by.iter().all(|a| a == who)
    })
}

/// How many rows `who` deleted and how many they added among `pieces` of their suggestion. An inner
/// table's rows go with the row it is in.
pub(super) fn count(doc: &Document, story: StoryRef, who: &str, pieces: &[super::Piece]) -> (usize, usize) {
    let (mut deleted, mut added) = (BTreeSet::new(), BTreeSet::new());
    for pc in pieces {
        let by = |row: &Row| {
            let mark = if pc.del.is_some() { row.props.del } else { row.props.ins };
            mark.is_some_and(|r| author(doc, r) == who)
        };
        if let Some(path) = rows_around(&pc.path).filter(|p| row_at(doc, story, p).is_some_and(by)).last() {
            if pc.del.is_some() { &mut deleted } else { &mut added }.insert(path);
        }
    }
    (deleted.len(), added.len())
}

/// Whether a suggestion of `who` may go on from the text at `a` to the text at `b`: not from a row
/// they added or deleted into one that only has words of theirs, nor the other way round. All that is in one
/// such row goes together, inner tables too.
pub(super) fn may_join(doc: &Document, story: StoryRef, who: &str, a: &Path, b: &Path) -> bool {
    let in_theirs = |path: &Path| {
        rows_around(path)
            .filter_map(|r| row_at(doc, story, &r))
            .any(|row| [row.props.ins, row.props.del].into_iter().flatten().any(|r| author(doc, r) == who))
    };
    in_theirs(a) == in_theirs(b)
}

/// What a row holds.
#[derive(Default)]
struct Left {
    /// Words, a picture, a note or a table that nobody suggested.
    words: bool,
    /// Anything at all that nobody added: also blanks, the end of a cell, an inner table's row.
    old: bool,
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
                            left.add(doc, row.props.ins, row.props.del, true, true);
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
            let mut real =
                p.text.get(r).unwrap_or("").char_indices().filter(|(i, ch)| *ch != OBJ || p.object_at(start + i).is_some_and(|o| !is_anchor(o)));
            let some = real.clone().next().is_some();
            self.add(doc, c.ins, c.del, real.any(|(_, ch)| !ch.is_whitespace()), some);
        }
        self.add(doc, p.mark.ins, p.mark.del, false, true);
    }

    fn add(&mut self, doc: &Document, ins: Option<u32>, del: Option<u32>, words: bool, some: bool) {
        self.open.add(doc, ins, del);
        self.old |= some && ins.is_none();
        self.words |= words && ins.is_none() && del.is_none();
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
