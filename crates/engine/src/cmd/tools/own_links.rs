//! Links that the program made from an address in the text (StarDocs 0083). Such a link goes where its
//! words say, so it follows them when they are edited. A link that goes anywhere else was made by somebody,
//! and no edit of its text changes its target.
//!
//! As with tracked formatting (`fmt_revisions`), no command does this itself: after every command that edits
//! the document, [`follow`] compares the paragraphs it changed with the document before it. So typing,
//! deleting, cutting, dragging, pasting and replacing are all covered, inside the command's own undo step.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use wordcraft_doc::para::OBJ;
use wordcraft_doc::{Block, Document, Paragraph, Path, Pos, StoryRef};

use super::may_take_away;
use crate::{Selection, Session};

/// Tables nested deeper than this aren't compared (hostile documents).
const MAX_DEPTH: usize = 16;

/// Where a word that is a web address leads, and how many of its bytes are the address (closing
/// punctuation stays outside); None when it isn't one.
pub(crate) fn target_of(word: &str) -> Option<(String, usize)> {
    let lower = word.to_ascii_lowercase();
    let www = lower.starts_with("www.");
    if !(www || lower.starts_with("http://") || lower.starts_with("https://")) || word.len() <= 8 {
        return None;
    }
    let url = word.trim_end_matches(|c: char| ".,;:!?)]\"'”’".contains(c));
    Some((if www { format!("http://{url}") } else { url.to_string() }, url.len()))
}

/// Does `c` end an address: a space, or an object such as a field?
fn ends(c: char) -> bool {
    c.is_whitespace() || c == OBJ
}

/// Neighbouring text of one paragraph with the same target.
#[derive(Clone, PartialEq)]
struct Linked {
    target: String,
    /// Every letter, also those marked as deleted.
    text: String,
    /// The text without the letters marked as deleted.
    shown: String,
    /// The text without anybody's insertions, then with those of one author at a time: who made the link
    /// may have suggested it, and somebody else a change in it. The last says whether any of these letters
    /// is still there, not marked as deleted.
    by_author: Vec<(Option<String>, String, bool)>,
}

impl Linked {
    /// Does the link go where its words say, now or before a suggestion in it? An address that is struck out
    /// whole says nothing any more: what stands beside it is a title that somebody chose.
    fn own(&self) -> bool {
        let says = |t: &String| target_of(t).is_some_and(|(to, _)| to == self.target);
        says(&self.shown) || self.by_author.iter().any(|(_, t, there)| *there && says(t))
    }

    /// Is this what stayed of `old`, an address, when letters were taken out? Anything else was written by
    /// somebody, such as a title for the address, and keeps its link.
    fn rest_of(&self, old: &Linked) -> bool {
        let mut letters = old.text.chars();
        target_of(&old.text).is_some_and(|(to, _)| to == old.target)
            && self.shown.chars().filter(|c| !ends(*c)).all(|c| letters.any(|o| o == c))
    }
}

fn linked(doc: &Document, para: &Paragraph) -> Vec<(Range<usize>, Linked)> {
    let mut out: Vec<(Range<usize>, Linked)> = Vec::new();
    for (r, c) in para.run_ranges() {
        let (Some(target), Some(text)) = (&c.link, para.text.get(r.clone())) else { continue };
        if !out.last().is_some_and(|(before, l)| before.end == r.start && l.target == *target) {
            let by_author = vec![(None, String::new(), false)];
            out.push((r.start..r.start, Linked { target: target.clone(), text: String::new(), shown: String::new(), by_author }));
        }
        let Some((range, l)) = out.last_mut() else { continue };
        range.end = r.end;
        l.text.push_str(text);
        if c.del.is_none() {
            l.shown.push_str(text);
        }
        let author = c.ins.map(|i| doc.revisions.get(i as usize).map(|r| r.author.clone()).unwrap_or_default());
        if author.is_some() && !l.by_author.iter().any(|(a, ..)| *a == author) {
            let (plain, there) = l.by_author.first().map(|(_, t, there)| (t.clone(), *there)).unwrap_or_default();
            l.by_author.push((author.clone(), plain, there));
        }
        for (a, t, there) in &mut l.by_author {
            if author.is_none() || *a == author {
                t.push_str(text);
                *there |= c.del.is_none();
            }
        }
    }
    out
}

/// The program's own link whose bytes in the paragraph at `at` are the ones `wanted`.
pub(crate) fn own_link(s: &Session, at: &Pos, wanted: impl Fn(&Range<usize>) -> bool) -> Option<Range<usize>> {
    linked(&s.doc, s.doc.para_at(at)?).into_iter().find(|(r, l)| wanted(r) && l.own()).map(|(r, _)| r)
}

/// Is the word at `start..end`, which holds a link, the program's own link with plain letters typed right
/// behind it that belong to the address?
pub(crate) fn goes_on(s: &Session, at: &Pos, start: usize, end: usize) -> bool {
    let Some(link) = own_link(s, at, |r| r.start == start && r.end < end) else { return false };
    let word = s.doc.para_at(at).and_then(|p| p.text.get(start..end)).and_then(target_of);
    word.is_some_and(|(_, len)| start + len > link.end) && !super::has_link(s, at, link.end, end)
}

type Found = (StoryRef, Path, Range<usize>, Linked);

/// The links in the blocks of `blocks` that aren't also in `other`.
fn collect(doc: &Document, story: StoryRef, blocks: &[Arc<Block>], other: &[Arc<Block>], at: &mut Vec<u32>, out: &mut Vec<Found>) {
    let same = blocks.iter().zip(other).take_while(|(a, b)| Arc::ptr_eq(a, b)).count();
    if same == blocks.len() || at.len() > MAX_DEPTH * 3 {
        return;
    }
    // Most commands change one paragraph: what is the same at the end is skipped too.
    let tail = blocks.iter().skip(same).rev().zip(other.iter().skip(same).rev()).take_while(|(a, b)| Arc::ptr_eq(a, b)).count();
    let kept: HashSet<*const Block> = other.iter().take(other.len() - tail).skip(same).map(Arc::as_ptr).collect();
    for (i, block) in blocks.iter().enumerate().take(blocks.len() - tail).skip(same).filter(|(_, b)| !kept.contains(&Arc::as_ptr(b))) {
        at.push(i as u32);
        match &**block {
            Block::Para(p) => out.extend(linked(doc, p).into_iter().map(|(r, l)| (story, Path(at.clone()), r, l))),
            Block::Table(t) => {
                let there = other.get(i).and_then(|b| match &**b {
                    Block::Table(t) => Some(t),
                    Block::Para(_) => None,
                });
                for (r, row) in t.rows.iter().enumerate() {
                    for (c, cell) in row.cells.iter().enumerate() {
                        at.extend([r as u32, c as u32]);
                        let cell_there = there.and_then(|t| t.rows.get(r)?.cells.get(c)).map_or(&[][..], |c| &c.blocks[..]);
                        collect(doc, story, &cell.blocks, cell_there, at, out);
                        at.truncate(at.len() - 2);
                    }
                }
            }
        }
        at.pop();
    }
}

fn changed(doc: &Document, other: &Document) -> Vec<Found> {
    let mut out = Vec::new();
    collect(doc, StoryRef::Body, &doc.body, &other.body, &mut Vec::new(), &mut out);
    for (k, part) in &doc.parts {
        let there = other.parts.get(k).map_or(&[][..], |p| &p.blocks[..]);
        collect(doc, StoryRef::Part(*k), &part.blocks, there, &mut Vec::new(), &mut out);
    }
    out
}

/// Commands that choose a target themselves, or bring back or bring in a whole document.
fn chooses(id: &str) -> bool {
    // Capitals change how an address looks, not where it goes.
    matches!(id, "insert.link" | "insert.removeLink" | "fields.unlink" | "format.changeCase" | "review.compare" | "review.combine")
        || matches!(id, "edit.undo" | "edit.undoTo" | "edit.redo")
        || id.starts_with("file.")
        || id.starts_with("mailings.")
}

/// After the command `id` edited `before` into the session's document: a link of the program whose words it
/// changed goes where they say now, or is no link any more when they are no address.
pub(crate) fn follow(s: &mut Session, id: &str, before: &Document, sel_before: &Selection) {
    if chooses(id) {
        return;
    }
    let now = changed(&s.doc, before);
    if now.is_empty() {
        return;
    }
    // What is the same before and after is none of this command's doing.
    let mut gone = changed(before, &s.doc);
    let mut new = Vec::new();
    for found in now {
        match gone.iter().position(|g| g.3 == found.3) {
            Some(i) => drop(gone.swap_remove(i)),
            None => new.push(found),
        }
    }
    // A link that was selected whole was replaced by the paste: a pasted link keeps the target it came with.
    if id.starts_with("edit.paste") {
        let (from, to) = sel_before.ordered();
        let end = |off: usize, story: &StoryRef, path: &Path| Pos { story: *story, path: path.clone(), off };
        gone.retain(|(story, path, r, _)| end(r.start, story, path) < from || end(r.end, story, path) > to);
    }
    // Deciding on a suggestion settles it; suggesting itself leaves other people's text as it is.
    let decides = id.starts_with("review.accept") || id.starts_with("review.reject");
    for (story, path, range, link) in &new {
        // The links with this target that the command changed: all of them must be the program's.
        let from: Vec<&Linked> = gone.iter().map(|(.., g)| g).filter(|g| g.target == link.target).collect();
        if from.is_empty() || !from.iter().all(|g| g.own()) {
            continue;
        }
        let at = Pos { story: *story, path: path.clone(), off: range.start };
        if !decides && !may_take_away(s, &at, range.start, range.end) {
            continue;
        }
        // Up to the first space or object; what comes behind it is no part of the address.
        let target = link.shown.split(ends).next().and_then(target_of).map(|(to, _)| to);
        // No other address in it: letters were taken out of the old one, or this is the text of a link that
        // somebody chose (a title, also one that was pasted) and stays as it is.
        let same = target.as_ref().is_none_or(|to| *to == link.target);
        if same && !from.iter().any(|g| link.rest_of(g)) {
            continue;
        }
        let Ok(para) = s.doc.para_mut(*story, path) else { continue };
        let stop = para
            .run_ranges()
            .filter(|(r, c)| c.del.is_none() && r.start >= range.start && r.end <= range.end)
            .find_map(|(r, _)| para.text.get(r.clone())?.find(ends).map(|i| r.start + i))
            .unwrap_or(range.end);
        let stop = if target.is_some() { stop } else { range.start };
        if target.as_ref().is_some_and(|to| *to != link.target) {
            let _ = para.format(range.start, stop, &|c| c.link = target.clone());
        }
        if stop < range.end {
            let _ = para.format(stop, range.end, &|c| *c = c.unlinked());
        }
    }
}
