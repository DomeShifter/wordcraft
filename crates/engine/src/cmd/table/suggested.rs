//! Rows put into a table and taken out of it. With Track Changes on both are suggestions (StarDocs
//! card 648): the row is marked, and so is the end of each of its cells, which gives an empty row
//! its card and its change bar too. What settling them does is in [`super::super::review`]'s rows.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::{Block, CmdError, Paragraph, Path, Pos, RevisionKind, Selection, Session, StoryRef};
use crate::cmd::review::{is_own_row, remove_row, remove_table};
use wordcraft_doc::Row;

/// Insert `n` empty rows like row `like` at `at`. A table that is full takes fewer.
pub(in crate::cmd) fn insert_rows(s: &mut Session, story: StoryRef, table: &Path, at: usize, like: usize, n: usize) -> Result<(), CmdError> {
    let t = s.doc.table_mut(story, table)?;
    let before = t.rows.len();
    for _ in 0..n {
        t.insert_row(at, like);
    }
    let added = t.rows.len().saturating_sub(before);
    if added == 0 || !s.doc.settings.track_changes {
        return Ok(());
    }
    let rid = crate::cmd::new_revision(s, RevisionKind::Insert);
    for row in s.doc.table_mut(story, table)?.rows.iter_mut().skip(at).take(added) {
        row.props.ins = Some(rid);
        for p in row.cells.iter_mut().filter_map(|c| c.blocks.last_mut()) {
            if let Block::Para(p) = Arc::make_mut(p) {
                p.mark.ins = Some(rid);
                p.touch();
            }
        }
    }
    Ok(())
}

/// Delete `rows` of the table at `table`, and the table with its last row; refused when that deletes
/// a locked content control. With Track Changes on, a row that is this author's own addition goes at
/// once, as their own text does, and any other is marked deleted with everything in it. Returns
/// whether rows stay marked; the caret is then where the first of `rows` was.
pub(super) fn delete_rows(s: &mut Session, story: StoryRef, table: &Path, rows: &BTreeSet<usize>) -> Result<bool, CmdError> {
    for (a, b) in spans(s, story, table, rows) {
        crate::cmd::controls::check_delete(s, &a, &b)?;
    }
    let path = |r: usize| Path(table.0.iter().copied().chain([r as u32]).collect());
    let Some(t) = s.doc.table(story, table) else { return Err(CmdError::Failed("no table".into())) };
    if !s.doc.settings.track_changes {
        if rows.len() >= t.rows.len() {
            remove_table(s, story, table)?;
        } else {
            for r in rows.iter().rev() {
                remove_row(s, story, &path(*r))?;
            }
        }
        return Ok(false);
    }
    let own: BTreeSet<usize> = rows.iter().copied().filter(|r| is_own_row(&s.doc, story, &path(*r), &s.author)).collect();
    // A row already marked deleted has nothing left to mark, but for words added since.
    let open = |r: &usize| !own.contains(r) && t.rows.get(*r).is_some_and(|row| row.props.del.is_none() || has_live_text(row));
    let mark: BTreeSet<usize> = rows.iter().copied().filter(open).collect();
    if own.is_empty() && mark.is_empty() {
        return Err(super::clear::already_deleted(s));
    }
    // Before any row goes, while every place is still right; the end first, for the same reason.
    if !mark.is_empty() {
        let rid = crate::cmd::new_revision(s, RevisionKind::Delete);
        for (a, b) in spans(s, story, table, &mark).into_iter().rev() {
            crate::cmd::track_delete_as(s, &a, &b, rid)?;
        }
        let t = s.doc.table_mut(story, table)?;
        for r in &mark {
            if let Some(row) = t.rows.get_mut(*r) {
                mark_deleted(row, rid);
            }
        }
    }
    for r in own.iter().rev() {
        remove_row(s, story, &path(*r))?;
    }
    if let Some(r) = rows.first().filter(|_| !mark.is_empty()) {
        s.sel = Selection::caret(s.doc.clamp(&Pos { story, path: Path([path(*r).0, vec![0, 0]].concat()), off: 0 }));
    }
    Ok(!mark.is_empty())
}

/// The text of `rows`, from the first letter to the last of each stretch of rows that touch.
fn spans(s: &Session, story: StoryRef, table: &Path, rows: &BTreeSet<usize>) -> Vec<(Pos, Pos)> {
    let mut out: Vec<(Pos, Pos)> = Vec::new();
    let mut last = None;
    for path in s.doc.para_paths(story).into_iter().filter(|p| p.0.starts_with(&table.0)) {
        let Some(r) = path.0.get(table.0.len()).map(|r| *r as usize).filter(|r| rows.contains(r)) else { continue };
        let end = Pos { story, off: s.doc.para(story, &path).map_or(0, Paragraph::len), path: path.clone() };
        match out.last_mut().filter(|_| last.is_some_and(|l| r <= l + 1)) {
            Some((_, b)) => *b = end,
            None => out.push((Pos { story, path, off: 0 }, end)),
        }
        last = Some(r);
    }
    out
}

/// Whether `row` has text that isn't marked deleted.
fn has_live_text(row: &Row) -> bool {
    row.cells.iter().flat_map(|c| &c.blocks).any(|b| match &**b {
        Block::Para(p) => p.run_ranges().any(|(r, c)| !r.is_empty() && c.del.is_none()),
        Block::Table(t) => t.rows.iter().any(has_live_text),
    })
}

/// Mark `row`, all its paragraphs' ends and the rows of the tables in it as deleted, where they are
/// not yet. Marking text leaves out the end of a cell and of a paragraph before an inner table; and
/// an inner table without marks would keep the row when the deletion is accepted.
fn mark_deleted(row: &mut Row, rid: u32) {
    row.props.del.get_or_insert(rid);
    for b in row.cells.iter_mut().flat_map(|c| &mut c.blocks) {
        match Arc::make_mut(b) {
            Block::Table(t) => t.rows.iter_mut().for_each(|row| mark_deleted(row, rid)),
            Block::Para(p) => {
                p.mark.del.get_or_insert(rid);
                p.touch();
            }
        }
    }
}
