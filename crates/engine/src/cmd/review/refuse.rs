//! The document as it was before its open suggestions (StarDocs card 648), for a copy that goes
//! out as a PDF. Reject All undoes every tracked change; this also takes away what a suggestion
//! brought without a mark of its own (a note's number, a table row), and keeps the caret where it
//! was in the text that stays, so "this page" is still the same page.

use std::collections::{BTreeMap, BTreeSet};

use wordcraft_doc::para::{InlineObject, OBJ};
use wordcraft_doc::{Document, Paragraph, Part, PartKind, Path, Pos, StoryRef, props::VMerge};

use super::changes::{resolve_para, resolve_rest};
use super::rows::{Settling, row_at};
use crate::{CmdError, Selection, Session};

/// Refuse every open suggestion in `s`. The tables and rows of the body that went, in the order
/// they did: each path is the place at that moment.
pub(crate) fn refuse_all(s: &mut Session) -> Result<Vec<Path>, CmdError> {
    if s.doc.revisions.is_empty() {
        return Ok(Vec::new());
    }
    let mut kept = Kept::new(&s.doc, &s.sel);
    let notes: BTreeSet<u32> = s.doc.parts.iter().filter(|(id, part)| only_suggested(**id, part, &s.doc)).map(|(id, _)| *id).collect();
    let stories = |doc: &Document| -> Vec<StoryRef> { std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|k| StoryRef::Part(*k))).collect() };
    for story in stories(&s.doc) {
        // Last one first, so that the places of the others stay right.
        for path in suggested_tables(&s.doc, story, &notes).into_iter().rev() {
            let (at, parent) = (path.last(), &path.0[..path.0.len() - 1]);
            if is_row(&path) {
                s.doc.table_mut(story, &Path(parent.to_vec()))?.rows.remove(at);
            } else {
                s.doc.remove_block(story, &path)?;
            }
            kept.gone(story, &path);
        }
    }
    s.doc.parts.retain(|id, _| !notes.contains(id));
    for story in stories(&s.doc) {
        let paths = s.doc.para_paths(story);
        for (i, path) in paths.iter().enumerate().rev() {
            // Paragraphs nobody suggested anything in stay the same ones.
            if s.doc.para(story, path).is_some_and(|p| is_marked(p) || p.objects.iter().any(|o| is_note(o, &notes))) {
                refuse_para(s, story, path, &notes, &mut kept)?;
            }
            for gone in (Settling::All { accept: false }).settled(s, story, path, i.checked_sub(1).map(|k| &paths[k]))? {
                kept.gone(story, &gone);
            }
        }
    }
    resolve_rest(s, false)?;
    let went = std::mem::take(&mut kept.went);
    s.sel = kept.selection(&s.doc);
    s.clamp_selection();
    Ok(went)
}

fn refuse_para(s: &mut Session, story: StoryRef, path: &Path, notes: &BTreeSet<u32>, kept: &mut Kept) -> Result<(), CmdError> {
    let p = s.doc.para_mut(story, path)?;
    let numbers: Vec<usize> = p.objects_with_offsets().filter(|(_, o)| is_note(o, notes)).map(|(off, _)| off).collect();
    for off in numbers.into_iter().rev() {
        p.delete(off, off + OBJ.len_utf8())?;
        kept.cut(story, path, off, off + OBJ.len_utf8());
    }
    let suggested: Vec<_> = p.run_ranges().filter(|(_, c)| c.ins.is_some()).map(|(r, _)| r).collect();
    for r in suggested.into_iter().rev() {
        kept.cut(story, path, r.start, r.end);
    }
    let all = (0, p.len());
    resolve_para(s, story, path, all, (false, true), false)?;
    if s.doc.para(story, path).is_some_and(|p| p.mark.ins.is_some()) && crate::cmd::has_next_para(s, story, path) {
        let moved = hand_on_anchors(s, story, path)?;
        let next = path.with_last(path.last() + 1);
        kept.grown(story, &next, moved);
        let len = s.doc.para(story, path).map_or(0, Paragraph::len);
        kept.joined(story, path, len);
    }
    resolve_para(s, story, path, (0, 0), (true, false), false)
}

/// A paragraph left with nothing but the ends of comments and bookmarks is as good as empty: they
/// go to the start of the next one, or that one would take over this one's style. Returns how many
/// bytes the next one grew.
fn hand_on_anchors(s: &mut Session, story: StoryRef, path: &Path) -> Result<usize, CmdError> {
    let p = s.doc.para_mut(story, path)?;
    if p.is_empty() || !p.text.chars().all(|c| c == OBJ) || !p.objects.iter().all(is_anchor) {
        return Ok(0);
    }
    let anchors: Vec<_> = p.objects_with_offsets().map(|(off, o)| (off, o.clone(), p.props_of_char(off).clone())).collect();
    let len = p.len();
    p.delete(0, len)?;
    let next = s.doc.para_mut(story, &path.with_last(path.last() + 1))?;
    for (off, o, props) in anchors {
        next.insert_object(off, o, &props)?;
    }
    Ok(len)
}

pub(super) fn is_anchor(o: &InlineObject) -> bool {
    matches!(
        o,
        InlineObject::BookmarkStart { .. } | InlineObject::BookmarkEnd { .. } | InlineObject::CommentStart { .. } | InlineObject::CommentEnd { .. }
    )
}

fn is_note(o: &InlineObject, notes: &BTreeSet<u32>) -> bool {
    matches!(o, InlineObject::NoteRef { id, .. } if notes.contains(id))
}

fn is_marked(p: &Paragraph) -> bool {
    p.mark.ins.is_some()
        || p.mark.del.is_some()
        || p.mark.fmt_change.is_some()
        || p.props.fmt_change.is_some()
        || p.props.num_change.is_some()
        || p.section.as_ref().is_some_and(|x| x.fmt_change.is_some())
        || p.runs.iter().any(|r| r.props.ins.is_some() || r.props.del.is_some() || r.props.fmt_change.is_some())
}

/// Whether `p` had an automatic number or bullet before the suggestions: nobody typed it, but it
/// shows.
fn was_numbered(doc: &Document, p: &Paragraph) -> bool {
    let props = p.props.fmt_change.as_ref().map_or(&p.props, |c| &c.old);
    props.numbering.or_else(|| doc.styles.resolve_para(props).numbering).is_some_and(|n| n.num != 0)
}

/// What a paragraph or row holds besides blanks, anchors and the numbers of notes that go.
#[derive(Clone, Copy, Default)]
struct Words {
    suggested: bool,
    kept: bool,
    /// The row says itself whether it was there before the suggestions.
    marked: bool,
}

impl Words {
    fn add(&mut self, doc: &Document, p: &Paragraph, notes: &BTreeSet<u32>) {
        self.kept |= p.mark.ins.is_none() && was_numbered(doc, p);
        for (r, c) in p.run_ranges() {
            let start = r.start;
            let any = p.text.get(r).unwrap_or("").char_indices().any(|(i, ch)| match ch {
                OBJ => p.object_at(start + i).is_some_and(|o| !is_anchor(o) && !is_note(o, notes)),
                ch => !ch.is_whitespace(),
            });
            self.suggested |= any && c.ins.is_some();
            self.kept |= any && c.ins.is_none();
        }
    }
    fn go(self) -> bool {
        self.suggested && !self.kept && !self.marked
    }
}

/// Whether the note `id` holds suggested words and no others: a note put in while Suggesting. Its
/// number in the text has no mark that says so.
fn only_suggested(id: u32, part: &Part, doc: &Document) -> bool {
    if !matches!(part.kind, PartKind::Footnote | PartKind::Endnote) {
        return false;
    }
    let (story, own) = (StoryRef::Part(id), BTreeSet::from([id]));
    let mut words = Words::default();
    doc.para_paths(story).iter().filter_map(|path| doc.para(story, path)).for_each(|p| words.add(doc, p, &own));
    words.go()
}

/// A table's path ends in its block, a row's in its place in the table (see [`Path`]).
fn is_row(path: &Path) -> bool {
    path.0.len() % 3 == 2
}

/// The tables and rows of `story` with suggested words and no others, in document order. A row
/// that takes part in a merged cell only goes with its whole table. This is a guess from the
/// words, for rows without a mark of their own: a marked row goes or stays by its mark. A table put
/// in has no marks, so it goes by its other rows, whatever was added to it since.
fn suggested_tables(doc: &Document, story: StoryRef, notes: &BTreeSet<u32>) -> BTreeSet<Path> {
    let mut tables: BTreeMap<Path, BTreeMap<u32, Words>> = BTreeMap::new();
    for path in doc.para_paths(story) {
        let Some(p) = doc.para(story, &path).filter(|_| path.0.len() > 3) else { continue };
        let mut in_old_row = false;
        for at in (1..path.0.len()).step_by(3).rev() {
            let row = tables.entry(Path(path.0[..at].to_vec())).or_default().entry(path.0[at]).or_default();
            row.add(doc, p, notes);
            if let Some(props) = row_at(doc, story, &Path(path.0[..=at].to_vec())).map(|r| &r.props) {
                row.marked |= props.is_marked();
                in_old_row |= props.del.is_some() && props.ins.is_none();
            }
            // A deleted row was there, and what it is in too.
            row.kept |= in_old_row;
        }
    }
    let mut out = BTreeSet::new();
    for (path, rows) in tables {
        let whole = Words { suggested: rows.values().any(|w| w.suggested && !w.marked), kept: rows.values().any(|w| w.kept), marked: false };
        if whole.go() {
            out.insert(path);
            continue;
        }
        let Some(table) = doc.table(story, &path) else { continue };
        for (r, _) in rows.into_iter().filter(|(_, w)| w.go()) {
            if table.rows.get(r as usize).is_some_and(|row| row.cells.iter().all(|c| c.props.vmerge == VMerge::None)) {
                out.insert(Path(path.0.iter().copied().chain([r]).collect()));
            }
        }
    }
    out
}

/// Both ends of the selection, moved along as text before them goes. Each end also has the place
/// of the note or text box it is in, for when that goes itself.
struct Kept {
    anchor: Vec<Pos>,
    focus: Vec<Pos>,
    /// The tables and rows of the body that went.
    went: Vec<Path>,
}

impl Kept {
    fn new(doc: &Document, sel: &Selection) -> Kept {
        let places = |pos: &Pos| {
            let mut out = vec![pos.clone()];
            while let Some(StoryRef::Part(id)) = out.last().map(|p| p.story).filter(|_| out.len() < 8) {
                let Some(p) = place_of(doc, id) else { break };
                out.push(p);
            }
            out
        };
        Kept { anchor: places(&sel.anchor), focus: places(&sel.focus), went: Vec::new() }
    }

    fn each(&mut self, story: StoryRef, f: impl Fn(&mut Pos)) {
        self.anchor.iter_mut().chain(&mut self.focus).filter(|p| p.story == story).for_each(f);
    }

    /// The bytes `a..b` of a paragraph went.
    fn cut(&mut self, story: StoryRef, path: &Path, a: usize, b: usize) {
        self.each(story, |p| {
            if p.path == *path && p.off > a {
                p.off -= p.off.min(b) - a;
            }
        });
    }

    /// A paragraph got `n` more bytes at its start.
    fn grown(&mut self, story: StoryRef, path: &Path, n: usize) {
        self.each(story, |p| {
            if p.path == *path {
                p.off += n;
            }
        });
    }

    /// The paragraph after the one at `path` joined it, after its `len` bytes.
    fn joined(&mut self, story: StoryRef, path: &Path, len: usize) {
        let next = path.with_last(path.last() + 1);
        self.each(story, |p| {
            if p.path == next {
                p.off += len;
                p.path = path.clone();
            } else {
                closed_up(&mut p.path, &next);
            }
        });
    }

    /// The table or row at `path` went: a caret in it goes to what is there now.
    fn gone(&mut self, story: StoryRef, path: &Path) {
        if story == StoryRef::Body {
            self.went.push(path.clone());
        }
        self.each(story, |p| {
            if p.path.0.starts_with(&path.0) {
                p.path.0.truncate(path.0.len());
                if is_row(path) {
                    p.path.0.extend([0, 0]);
                }
                p.off = 0;
            } else {
                closed_up(&mut p.path, path);
            }
        });
    }

    fn selection(self, doc: &Document) -> Selection {
        let end = |places: Vec<Pos>| {
            let there = |p: &Pos| match p.story {
                StoryRef::Body => true,
                StoryRef::Part(id) => doc.parts.get(&id).is_some_and(|part| {
                    !matches!(part.kind, PartKind::Footnote | PartKind::Endnote | PartKind::TextBox) || place_of(doc, id).is_some()
                }),
            };
            places.into_iter().find(there).unwrap_or_else(|| doc.start_of(StoryRef::Body))
        };
        Selection { anchor: end(self.anchor), focus: end(self.focus) }
    }
}

/// `path` after the block or row at `gone` went: what came after it in the same place is one up.
fn closed_up(path: &mut Path, gone: &Path) {
    let depth = gone.0.len() - 1;
    if path.0.len() > depth && path.0[..depth] == gone.0[..depth] && path.0[depth] > gone.0[depth] {
        path.0[depth] -= 1;
    }
}

/// Where the text shows the note or text box `id`.
fn place_of(doc: &Document, id: u32) -> Option<Pos> {
    match doc.parts.get(&id)?.kind {
        PartKind::TextBox => doc.text_box_anchor(id),
        PartKind::Footnote | PartKind::Endnote => {
            let stories = std::iter::once(StoryRef::Body).chain(doc.parts.keys().filter(|k| **k != id).map(|k| StoryRef::Part(*k)));
            stories.flat_map(|st| doc.para_paths(st).into_iter().map(move |path| (st, path))).find_map(|(story, path)| {
                let own = BTreeSet::from([id]);
                let off = doc.para(story, &path)?.objects_with_offsets().find(|(_, o)| is_note(o, &own))?.0;
                Some(Pos { story, path, off })
            })
        }
        _ => None,
    }
}
