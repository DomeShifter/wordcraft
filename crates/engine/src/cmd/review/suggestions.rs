//! Suggestions (StarDocs card 360): tracked insertions and deletions grouped as a person sees
//! them, so a replacement is one suggestion with one Accept and one Reject.
//!
//! A suggestion is every touching added or removed run (and tracked paragraph mark) by one
//! author, whatever the time between the edits. Comment anchors inside it don't end it. Another
//! author's run, untouched text, a formatting-only change or one end of a move does. In a table it
//! goes on into the next cell when the end of the cell is suggested too, so a pasted table is one; but
//! not between a row that is suggested itself and one that isn't.
//! Text one person added and another removed belongs to the remover's suggestion. Settling a suggestion
//! clears only its added/removed marks: anyone's pending formatting change stays pending, and
//! rejecting a removal of someone else's pending text leaves that text as their pending addition.
//! A table row its author added or deleted is settled with that text ([`super::rows`]).

use super::cards::CardId;
use super::open_changes::open_changes;
use super::rows::Settling;
use super::{CmdError, CmdResult, Selection, Session, StoryRef, Value, json, p, pos_json, sel_result};
use wordcraft_doc::Pos;
use wordcraft_doc::para::InlineObject;

/// One run (or paragraph mark) of a suggestion: its paragraph, its range there (a mark is at the
/// paragraph's end), and its insertion / deletion revisions.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub path: wordcraft_doc::Path,
    pub from: usize,
    pub to: usize,
    pub mark: bool,
    pub ins: Option<u32>,
    pub del: Option<u32>,
}

/// One suggestion: where it starts and ends, whose it is, its newest revision date, the text it
/// removes (`old`) and adds (`new`), shortened to [`super::DELETION_TEXT_CHARS`], how many table rows
/// its author deletes and adds with it, and its pieces in document order.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub start: Pos,
    pub end: Pos,
    pub author: String,
    pub date: String,
    pub old: String,
    pub new: String,
    pub rows_deleted: usize,
    pub rows_added: usize,
    pub pieces: Vec<Piece>,
}

impl Suggestion {
    /// `replace`, `insert` or `delete`.
    pub fn kind(&self) -> &'static str {
        match (self.old.is_empty() && self.rows_deleted == 0, self.new.is_empty() && self.rows_added == 0) {
            (false, false) => "replace",
            (true, _) => "insert",
            (false, true) => "delete",
        }
    }
}

/// The suggestions in `story`, in document order. The one grouping rule for the margin cards,
/// the list and accept/reject.
pub fn suggestions(s: &Session, story: StoryRef) -> Vec<Suggestion> {
    let doc = &s.doc;
    let rev = |r: Option<u32>| r.and_then(|r| doc.revisions.get(r as usize));
    let mut out: Vec<Suggestion> = Vec::new();
    // Where the last suggestion ends while the next piece may still join it.
    let mut open: Option<Pos> = None;
    for path in doc.para_paths(story) {
        let Some(para) = doc.para(story, &path) else {
            open = None;
            continue;
        };
        let mk = |off| Pos { story, path: path.clone(), off };
        let after_mark = if crate::cmd::has_next_para(s, story, &path) {
            Pos { story, path: path.with_last(path.last().saturating_add(1)), off: 0 }
        } else {
            mk(para.len())
        };
        let runs = para.run_ranges().map(|(r, c)| (r.start, r.end, false, c.ins, c.del));
        let mark = std::iter::once((para.len(), para.len(), true, para.mark.ins, para.mark.del));
        for (from, to, is_mark, ins, del) in runs.chain(mark) {
            let a = mk(from);
            let b = if is_mark { after_mark.clone() } else { mk(to) };
            if ins.is_none() && del.is_none() {
                // A comment anchor inside a suggestion doesn't end it; other text does.
                let anchor = !is_mark && only_anchors(para, from, to);
                open = if anchor && open.as_ref() == Some(&a) { Some(b) } else { None };
                continue;
            }
            // One end of a move keeps its own Moved balloon and never joins.
            if doc.move_name(ins).is_some() || doc.move_name(del).is_some() {
                open = None;
                continue;
            }
            // Text added by one person and removed by another is the remover's.
            let author = rev(del.or(ins)).map(|r| r.author.clone()).unwrap_or_default();
            // On into the next cell of a table, or from the paragraph before it into a new table.
            let next_cell = open.is_some()
                && out.last().and_then(|g| g.pieces.last()).is_some_and(|pc| {
                    (same_table(&pc.path, &path) && super::rows::may_join(doc, story, &author, &pc.path, &path))
                        || (para.mark.ins.is_some() && before_table(&pc.path, &path))
                });
            let joins = (open.as_ref() == Some(&a) || next_cell) && out.last().is_some_and(|g| g.author == author);
            if !joins {
                out.push(Suggestion {
                    start: a.clone(),
                    end: a.clone(),
                    author,
                    date: String::new(),
                    old: String::new(),
                    new: String::new(),
                    rows_deleted: 0,
                    rows_added: 0,
                    pieces: Vec::new(),
                });
            }
            let Some(g) = out.last_mut() else { continue };
            g.end = b.clone();
            for r in [rev(ins), rev(del)].into_iter().flatten() {
                if r.date > g.date {
                    g.date = r.date.clone();
                }
            }
            if joins && next_cell && open.as_ref() != Some(&a) {
                end_cell(&mut g.old);
                end_cell(&mut g.new);
            }
            let text = if is_mark { "¶" } else { para.text.get(from..to).unwrap_or("") };
            push_text(if del.is_some() { &mut g.old } else { &mut g.new }, text);
            g.pieces.push(Piece { path: path.clone(), from, to, mark: is_mark, ins, del });
            open = Some(b);
        }
    }
    for g in &mut out {
        (g.rows_deleted, g.rows_added) = super::rows::count(doc, story, &g.author, &g.pieces);
        // A whole row isn't shown with the end of its last cell.
        if g.rows_deleted + g.rows_added > 0 && g.pieces.last().is_some_and(|pc| pc.mark && pc.path.0.len() > 1) {
            end_cell(&mut g.old);
            end_cell(&mut g.new);
            g.old.truncate(g.old.trim_end().len());
            g.new.truncate(g.new.trim_end().len());
        }
    }
    out
}

/// Whether `from..to` holds nothing but comment anchors. They share a run with the plain text
/// beside them, so every character must be one.
pub(super) fn only_anchors(para: &wordcraft_doc::Paragraph, from: usize, to: usize) -> bool {
    let is_anchor = |k: usize| matches!(para.object_at(k), Some(InlineObject::CommentStart { .. } | InlineObject::CommentEnd { .. }));
    para.text.get(from..to).is_some_and(|t| t.char_indices().all(|(i, _)| is_anchor(from.saturating_add(i))))
}

/// Whether both paragraphs are in the same table of the text, in whichever cells.
pub(super) fn same_table(a: &wordcraft_doc::Path, b: &wordcraft_doc::Path) -> bool {
    a.0.len() > 1 && b.0.len() > 1 && a.0.first() == b.0.first()
}

/// Whether `b` is in the table that comes right after the paragraph `a`.
fn before_table(a: &wordcraft_doc::Path, b: &wordcraft_doc::Path) -> bool {
    a.0.len() == 1 && b.0.len() > 1 && a.0.first().map(|i| i.saturating_add(1)) == b.0.first().copied()
}

/// The end of a cell shows as a space before the next cell's text, and not at all in an empty one.
fn end_cell(out: &mut String) {
    if out.ends_with('¶') {
        out.pop();
        if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
}

/// Add `text` to a suggestion's shown text, shortened as a deletion balloon's is.
fn push_text(out: &mut String, text: &str) {
    let max = super::DELETION_TEXT_CHARS;
    let mut n = out.chars().count();
    for c in text.chars() {
        if n > max {
            return;
        }
        let c = match c {
            wordcraft_doc::para::OBJ => continue,
            '\t' | wordcraft_doc::para::LINE_BREAK | wordcraft_doc::para::PAGE_BREAK | wordcraft_doc::para::COLUMN_BREAK => ' ',
            c if c.is_control() => continue,
            c => c,
        };
        n += 1;
        out.push(if n > max { '…' } else { c });
    }
}

/// The suggestion whose own piece holds the letter at `pos`: the one after it, or with `before`
/// the one before it. At a border between two suggestions the clicked letter decides.
pub fn suggestion_at(list: &[Suggestion], pos: &Pos, before: bool) -> Option<usize> {
    list.iter().position(|g| holds(g, pos, before))
}

/// Whether the letter at `pos` (the one before it with `before`) is a piece of `g`.
pub(super) fn holds(g: &Suggestion, pos: &Pos, before: bool) -> bool {
    let hit = |pc: &Piece| {
        if pc.path != pos.path {
            return false;
        }
        if pc.mark {
            return !before && pos.off == pc.from;
        }
        let c = if before { pos.off.checked_sub(1) } else { Some(pos.off) };
        c.is_some_and(|c| pc.from <= c && c < pc.to)
    };
    g.start.story == pos.story && g.pieces.iter().any(hit)
}

/// Accept or reject one whole suggestion. Its pieces are settled from the end back (a paragraph's
/// text before its mark), so the earlier pieces' places stay right.
pub(super) fn resolve(s: &mut Session, g: &Suggestion, accept: bool) -> Result<(), CmdError> {
    let story = g.start.story;
    let mut rows = Settling::some(accept);
    for pc in &g.pieces {
        // Text one person added and another deleted is the second one's.
        rows.touch(&s.doc, story, &pc.path, pc.ins.filter(|_| pc.del.is_none()), pc.del);
    }
    let mut i = g.pieces.len();
    while i > 0 {
        let path = g.pieces[i - 1].path.clone();
        let mut j = i;
        while j > 0 && g.pieces[j - 1].path == path {
            j -= 1;
        }
        let chunk = &g.pieces[j..i];
        for pc in chunk.iter().rev().filter(|pc| !pc.mark) {
            let para = s.doc.para_mut(story, &pc.path)?;
            let removes = if pc.del.is_some() { accept } else { !accept };
            if removes {
                para.delete(pc.from, pc.to)?;
            } else if pc.del.is_some() {
                // A rejected removal: the text stays; someone's pending addition of it stays too.
                para.format(pc.from, pc.to, &|c| c.del = None)?;
            } else {
                para.format(pc.from, pc.to, &|c| c.ins = None)?;
            }
        }
        if chunk.iter().any(|pc| pc.mark) {
            resolve_mark(s, story, &path, accept)?;
        }
        rows.settled(s, story, &path, j.checked_sub(1).map(|k| &g.pieces[k].path))?;
        i = j;
    }
    Ok(())
}

/// Accept or reject the added / removed paragraph mark at `path`, leaving its formatting change.
fn resolve_mark(s: &mut Session, story: StoryRef, path: &wordcraft_doc::Path, accept: bool) -> Result<(), CmdError> {
    let para = s.doc.para_mut(story, path)?;
    let (ins, del) = (para.mark.ins, para.mark.del);
    let removes = if del.is_some() { accept } else { ins.is_some() && !accept };
    if removes && crate::cmd::remove_para_mark(s, story, path)? {
        return Ok(());
    }
    let para = s.doc.para_mut(story, path)?;
    if del.is_some() && !accept {
        para.mark.del = None;
    } else {
        para.mark.ins = None;
        para.mark.del = None;
    }
    para.touch();
    Ok(())
}

/// `review.accept` / `review.reject`. With `card`: the change on that card and nothing else, an
/// error when it is no longer open as the card says it (0088). With `pos` (and `side`, the clicked
/// letter is `after` it by default or `before` it): the whole suggestion there, an error when there
/// is none. With
/// `group`: the one change that "Go to" shows, at the caret or first in the selection, and nothing
/// else in the same place ([`super::one_change`]); without any, the next change is selected.
/// Without any of them: everything at the selection.
pub(super) fn resolve_then(s: &mut Session, v: &Value, accept: bool) -> CmdResult {
    let card = match v.get("card") {
        Some(x) => Some(serde_json::from_value::<CardId>(x.clone()).map_err(|e| CmdError::Params(format!("`card`: {e}")))?),
        None => None,
    };
    let clicked = match v.get("pos") {
        Some(x) => {
            let pos = crate::cmd::parse_pos(x).ok_or_else(|| CmdError::Params("`pos`: a position".into()))?;
            let before = match p::str(v, "side") {
                None | Some("after") => false,
                Some("before") => true,
                Some(_) => return Err(CmdError::Params("`side`: \"before\" or \"after\"".into())),
            };
            Some((pos, before))
        }
        None => None,
    };
    if let Some(id) = card {
        let found = open_changes(s).card(&id).map(super::one_change::Found::card);
        let found = found.ok_or_else(|| CmdError::Params("that change is no longer open".into()))?;
        super::one_change::settle(s, found, accept)?;
    } else if let Some((pos, before)) = clicked {
        let list = suggestions(s, pos.story);
        let g = suggestion_at(&list, &pos, before).and_then(|i| list.get(i));
        let g = g.ok_or_else(|| CmdError::Params("no suggestion at `pos`".into()))?;
        resolve(s, g, accept)?;
        s.sel = Selection::caret(g.start.clone());
        s.clamp_selection();
    } else if p::bool(v, "group") == Some(true) {
        let Some(found) = super::one_change::at_selection(s) else { return super::changes::nav_change(s, 1) };
        super::one_change::settle(s, found, accept)?;
    } else {
        return super::changes::resolve_sel_then(s, v, accept);
    }
    if p::bool(v, "next") == Some(true) { select_next(s) } else { sel_result(s) }
}

/// After a suggestion is settled: select the next change from the caret, a whole suggestion
/// when the next change is (part of) one.
fn select_next(s: &mut Session) -> CmdResult {
    let caret = s.sel.ordered().0;
    super::changes::select_next_unresolved(s)?;
    let picked = s.sel.ordered().0;
    let list = suggestions(s, caret.story);
    let wrapped = picked < caret;
    let g = list
        .iter()
        .find(|g| g.start >= caret && (wrapped || g.start <= picked))
        .or_else(|| list.iter().find(|g| g.start <= picked && picked <= g.end));
    if let Some(g) = g {
        super::open_changes::show(s, (g.start.clone(), g.end.clone()), None);
    }
    sel_result(s)
}

/// `review.trackedSuggestions`: the body's suggestions, one row each.
pub(super) fn list_suggestions(s: &mut Session, _: &Value) -> CmdResult {
    Ok(Value::Array(
        suggestions(s, StoryRef::Body)
            .iter()
            .map(|g| {
                json!({
                    "kind": g.kind(), "start": pos_json(&g.start), "end": pos_json(&g.end),
                    "author": g.author, "date": g.date, "old": g.old, "new": g.new,
                    "rowsDeleted": g.rows_deleted, "rowsAdded": g.rows_added,
                })
            })
            .collect(),
    ))
}
