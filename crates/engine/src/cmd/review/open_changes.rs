//! What is still open of the tracked changes in the whole document (StarDocs card 497): the one
//! count the Comments pane, Accept all / Reject all and a public link's reader go by.
//!
//! The suggestions of the text itself are cards ([`super::suggestion_groups`]), and so is formatting
//! of its letters, paragraph marks and paragraphs ([`super::cards`], 0088). Everything else is
//! counted beside them: formatting of sections, tables, rows and cells, a changed list number, a table
//! row without suggested text of its author, a moved passage, and all changes in headers, footers,
//! notes, text boxes, comments and note separators.
//!
//! It walks what [`super::changes`]'s `resolve_all` settles, to the same depth of nested tables, so it is
//! empty exactly when Accept all would leave the content as it is. Revisions nothing refers to
//! any more don't count.
//!
//! What one command did in one place is one change also without a card: marks of the same person,
//! moment and sort in touching paragraphs, or in one table, are counted together; both ends of a
//! move too.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;
use wordcraft_doc::props::CharProps;
use wordcraft_doc::section::SectionProps;
use wordcraft_doc::{Block, Blocks, Document, Paragraph, Path, Pos, Row, StoryRef, Table};

use super::cards::{Card, FormatChange};
use super::suggestions::only_anchors;
use super::{Suggestion, fmt_revisions, suggestion_groups};
use crate::{Selection, Session};

/// Containers in tables nested deeper than this aren't settled (`fmt_revisions`), nor are the
/// paragraphs there (`Document::para_paths`).
const MAX_DEPTH: usize = 16;

/// Everything Accept all would settle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpenChanges {
    /// The suggestions in the text, one card each, in reading order.
    pub cards: Vec<Suggestion>,
    /// Formatting of the text, one card each; [`Self::in_order`] has both.
    pub formats: Vec<FormatChange>,
    /// Every other change.
    pub others: Vec<OtherChange>,
    /// The place of each story a reader sees in the reading order.
    order: BTreeMap<StoryRef, usize>,
}

/// What Accept and Reject settle of a change without a card, or of formatting.
#[derive(Clone, Debug, PartialEq)]
pub struct OtherChange {
    /// Where it is; `None` where nobody can go: a header no page shows, a comment's text, the line
    /// above the notes.
    pub at: Option<(Pos, Pos)>,
    /// What Accept and Reject settle of it.
    pub(super) what: What,
}

/// What a change without a card is made of.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum What {
    /// Formatting, list numbers and table rows; empty where nobody can go.
    Marks(Vec<Spot>),
    /// Suggested words outside the body.
    Words(Box<Suggestion>),
    /// A move, by its name.
    Move(String),
}

/// One mark of revision `rev` in the document.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Spot {
    pub story: StoryRef,
    /// The paragraph, or for the parts of a table the cell, the row or the table itself.
    pub path: Path,
    pub part: Part,
    pub rev: u32,
}

/// What of a paragraph or table is marked, the innermost first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Part {
    /// The formatting of the letters between two places.
    Letters(usize, usize),
    /// The formatting of the paragraph mark.
    Mark,
    /// The formatting of the paragraph.
    Paragraph,
    /// Its list number.
    Numbering,
    /// The section that ends with the paragraph.
    Section,
    /// The document's last section, which no paragraph holds; its path is the last paragraph's.
    LastSection,
    Cell,
    RowFormat,
    /// The row itself, added or deleted.
    Row,
    Table,
}

impl OpenChanges {
    /// How many changes are open.
    pub fn total(&self) -> usize {
        self.cards.len().saturating_add(self.formats.len()).saturating_add(self.others.len())
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty() && self.formats.is_empty() && self.others.is_empty()
    }

    /// Every change but the suggested words of the body.
    pub(super) fn without_words(&self) -> impl Iterator<Item = &OtherChange> {
        self.formats.iter().map(|f| &f.change).chain(&self.others)
    }

    /// Whether [`Self::next_other`] has anywhere to go.
    pub fn has_place(&self) -> bool {
        self.others.iter().any(|o| o.at.is_some())
    }

    /// The first change without a card after `sel` in reading order, else the first of all.
    pub fn next_other(&self, sel: &Selection) -> Option<&OtherChange> {
        let key = |(a, b): &(Pos, Pos)| self.order.get(&a.story).map(|i| (*i, a.path.clone(), a.off, b.path.clone(), b.off));
        let here = key(&sel.ordered());
        let mut places: Vec<_> = self.others.iter().filter_map(|o| o.at.as_ref().and_then(key).map(|k| (k, o))).collect();
        places.sort_by(|(x, _), (y, _)| x.cmp(y));
        let next = here.and_then(|h| places.iter().find(|(k, _)| *k > h));
        next.or(places.first()).map(|(_, o)| *o)
    }
}

/// Select the next change without a card; false when there is none to go to. Accept and Reject
/// settle that change for as long as it stays selected, whatever else is in the same place.
pub fn go_to_next_other(s: &mut Session, open: &OpenChanges) -> bool {
    let Some(change) = open.next_other(&s.sel).cloned() else { return false };
    let Some((anchor, focus)) = change.at.clone() else { return false };
    show(s, (anchor, focus), Some(change));
    true
}

/// Select all that `card` is about, the caret at its start. Accept and Reject settle that card for as
/// long as it stays selected, as after [`go_to_next_other`].
pub fn go_to_card(s: &mut Session, card: Card<'_>) {
    let change = if let Card::Format(f) = card { Some(f.change.clone()) } else { None };
    show(s, (card.end().clone(), card.start().clone()), change);
}

/// Select `anchor..focus`, where `change` is; `None` for suggested words, which are found by their
/// place.
pub(super) fn show(s: &mut Session, (anchor, focus): (Pos, Pos), change: Option<OtherChange>) {
    s.sel = Selection { anchor, focus };
    s.clamp_selection();
    s.shown_change = change.map(|c| Box::new((s.sel.clone(), c)));
}

/// The open changes of the whole document. It reads every paragraph: keep the answer for as long
/// as the document stays the same.
pub fn open_changes(s: &Session) -> OpenChanges {
    let doc = &s.doc;
    let order: BTreeMap<StoryRef, usize> = doc.shown_stories().into_iter().enumerate().map(|(i, st)| (st, i)).collect();
    let mut walk = Walk {
        doc,
        formats: Vec::new(),
        letters: None,
        paragraphs: None,
        others: Vec::new(),
        latest: BTreeMap::new(),
        moves: BTreeMap::new(),
        place: Place::Hidden,
        para: 0,
        words: false,
        by: Vec::new(),
    };
    let mut cards = Vec::new();
    for story in std::iter::once(StoryRef::Body).chain(doc.parts.keys().map(|k| StoryRef::Part(*k))) {
        let Some(blocks) = doc.story(story) else { continue };
        walk.start(if order.contains_key(&story) { Place::Story(story) } else { Place::Hidden });
        walk.blocks(blocks, &mut Vec::new(), 0);
        if story == StoryRef::Body {
            walk.last_section(&doc.last_section);
        }
        if !walk.words {
            continue;
        }
        // Marks on no text at all are left alone by Accept all.
        let groups = suggestion_groups(s, story).into_iter().filter(|g| g.pieces.iter().any(|p| p.mark || p.from < p.to));
        if story == StoryRef::Body {
            cards.extend(groups);
        } else {
            let shown = order.contains_key(&story);
            walk.others.extend(groups.map(|g| OtherChange { at: shown.then(|| (g.start.clone(), g.end.clone())), what: What::Words(Box::new(g)) }));
        }
    }
    for sep in [&doc.footnote_separators, &doc.endnote_separators] {
        for blocks in [&sep.separator, &sep.continuation_separator, &sep.continuation_notice].into_iter().flatten() {
            walk.start(Place::Separator);
            walk.blocks(blocks, &mut Vec::new(), 0);
        }
    }
    OpenChanges { cards, formats: walk.formats, others: walk.others, order }
}

/// Whether letters have every setting of `props` themselves. A setting taken away isn't one to have:
/// most letters never had it.
fn already(props: &[Value], c: &CharProps) -> bool {
    let set = |v: &Value| !v.is_null() && *v != Value::Bool(false);
    if props.is_empty() || !props.iter().all(|d| set(&d["value"])) {
        return false;
    }
    let Ok(has) = serde_json::to_value(c.formatting()) else { return false };
    props.iter().all(|d| d["prop"].as_str().and_then(|k| has.get(k)) == Some(&d["value"]))
}

/// What is being read.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// A story a reader sees.
    Story(StoryRef),
    /// One nobody can go to.
    Hidden,
    /// A note separator: not a story, so its words have no suggestions of their own, and Accept
    /// all settles only the paragraphs outside its tables.
    Separator,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    Words,
    Format,
    Row,
}

/// A formatting change of a table, row or cell: which of them, its path and its revision.
type Format = (Part, Vec<u32>, u32);

/// Who added and who removed words.
#[derive(Default)]
struct By<'a> {
    ins: BTreeSet<&'a str>,
    del: BTreeSet<&'a str>,
}

struct Walk<'a> {
    doc: &'a Document,
    formats: Vec<FormatChange>,
    /// The card that the formatting of the next letters may still join: its place in `formats`.
    letters: Option<usize>,
    /// The last paragraph with formatting of its own, and its card.
    paragraphs: Option<(usize, usize)>,
    others: Vec<OtherChange>,
    /// The latest change of each sort, person and moment here: its last paragraph, and its place
    /// in `others`.
    latest: BTreeMap<(Sort, &'a str, &'a str), (usize, usize)>,
    /// The change each move is, by its name.
    moves: BTreeMap<&'a str, usize>,
    place: Place,
    /// Paragraphs read so far.
    para: usize,
    /// Suggested words were found here (moved ones aside).
    words: bool,
    /// Whose words are in the table rows around this place, the innermost last.
    by: Vec<By<'a>>,
}

impl<'a> Walk<'a> {
    fn start(&mut self, place: Place) {
        self.place = place;
        self.latest.clear();
        self.letters = None;
        self.paragraphs = None;
        self.para = 0;
        self.words = false;
    }

    fn author(&self, rev: u32) -> &'a str {
        self.doc.revisions.get(rev as usize).map_or("", |r| r.author.as_str())
    }

    fn pos(&self, path: &[u32], off: usize) -> Option<Pos> {
        let Place::Story(story) = self.place else { return None };
        Some(Pos { story, path: Path(path.to_vec()), off })
    }

    fn range(&self, path: &[u32], (a, b): (usize, usize)) -> Option<(Pos, Pos)> {
        self.pos(path, a).zip(self.pos(path, b))
    }

    /// The mark `part` of revision `rev` at `path`.
    fn spot(&self, path: &[u32], part: Part, rev: u32) -> Option<Spot> {
        let Place::Story(story) = self.place else { return None };
        Some(Spot { story, path: Path(path.to_vec()), part, rev })
    }

    /// A change of revision `rev` in the paragraphs `first..=last`.
    fn add(&mut self, sort: Sort, rev: u32, (first, last): (usize, usize), at: Option<(Pos, Pos)>, spot: Option<Spot>) {
        let date = self.doc.revisions.get(rev as usize).map_or("", |r| r.date.as_str());
        let key = (sort, self.author(rev), date);
        if let Some((end, i)) = self.latest.get_mut(&key).filter(|(end, _)| first <= end.saturating_add(1)) {
            *end = last.max(*end);
            if let Some(What::Marks(spots)) = self.others.get_mut(*i).map(|o| &mut o.what) {
                spots.extend(spot);
            }
            return;
        }
        self.latest.insert(key, (last, self.others.len()));
        self.others.push(OtherChange { at, what: What::Marks(spot.into_iter().collect()) });
    }

    /// Formatting of the body with a card: `props` that `part` of the paragraph at `path` got in
    /// revision `rev`. It joins `card` when that is the same person's and says the same. Returns
    /// the card it is on.
    fn format(&mut self, card: Option<usize>, (part, rev): (Part, u32), props: Vec<Value>, path: &[u32], at: (usize, usize)) -> Option<usize> {
        let ((start, end), spot) = self.range(path, at).zip(self.spot(path, part, rev))?;
        let (author, date) = (self.author(rev), self.doc.revisions.get(rev as usize).map_or("", |r| r.date.as_str()));
        let joins = |i: &usize| self.formats.get(*i).is_some_and(|f| f.author == author && f.props == props);
        let i = card.filter(joins).unwrap_or(self.formats.len());
        if let Some(f) = self.formats.get_mut(i) {
            if *date > *f.date {
                f.date = date.to_string();
            }
            f.change.at = Some((f.start.clone(), end.clone()));
            f.end = end;
            if let What::Marks(spots) = &mut f.change.what {
                spots.push(spot);
            }
            return Some(i);
        }
        let change = OtherChange { at: Some((start.clone(), end.clone())), what: What::Marks(vec![spot]) };
        self.formats.push(FormatChange {
            start,
            end,
            author: author.to_string(),
            date: date.to_string(),
            props,
            paragraph: part == Part::Paragraph,
            change,
        });
        Some(i)
    }

    /// Whether the card of the letters before `part` of `p` goes on past it though it isn't formatted
    /// there: comment anchors, the mark behind letters (a selection that starts inside a paragraph
    /// leaves its mark alone), new words of the same person, whose formatting is no change of its
    /// own, and letters that look like the card already: bold over words that were partly bold.
    fn goes_on(&self, p: &Paragraph, part: Part, (from, to): (usize, usize), c: &CharProps) -> bool {
        let Some(f) = self.letters.and_then(|i| self.formats.get(i)) else { return false };
        (if part == Part::Mark { to > 0 } else { only_anchors(p, from, to) })
            || c.ins.is_some_and(|ins| f.author == self.author(ins))
            || already(&f.props, c)
    }

    fn blocks(&mut self, blocks: &'a Blocks, path: &mut Vec<u32>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for (i, b) in blocks.iter().enumerate() {
            path.push(i as u32);
            match &**b {
                Block::Para(p) => self.paragraph(p, path, depth),
                Block::Table(t) => self.table(t, path, depth),
            }
            path.pop();
        }
    }

    fn paragraph(&mut self, p: &'a Paragraph, path: &[u32], depth: usize) {
        let here = (self.para, self.para);
        self.para = self.para.saturating_add(1);
        let len = p.len();
        if let Some(c) = p.section.as_ref().and_then(|x| x.fmt_change.as_ref()) {
            self.add(Sort::Format, c.rev, here, self.range(path, (len, len)), self.spot(path, Part::Section, c.rev));
        }
        if self.place == Place::Separator && depth > 0 {
            return;
        }
        let body = self.place == Place::Story(StoryRef::Body);
        if let Some(c) = p.props.fmt_change.as_ref().filter(|_| body) {
            let before = self.paragraphs.filter(|(n, _)| n.saturating_add(1) == here.0).map(|(_, i)| i);
            let card = self.format(before, (Part::Paragraph, c.rev), fmt_revisions::para_diff(&p.props), path, (0, len));
            self.paragraphs = card.map(|i| (here.0, i));
        }
        let formatting = p.props.fmt_change.as_ref().filter(|_| !body).map(|c| (Part::Paragraph, c.rev));
        let numbering = p.props.num_change.as_ref().map(|c| (Part::Numbering, c.rev));
        for (part, rev) in formatting.into_iter().chain(numbering) {
            self.add(Sort::Format, rev, here, self.range(path, (0, len)), self.spot(path, part, rev));
        }
        let runs = p.run_ranges().filter(|(r, _)| r.start < r.end).map(|(r, c)| (Part::Letters(r.start, r.end), (r.start, r.end), c));
        for (part, at, c) in runs.chain(std::iter::once((Part::Mark, (len, len), &p.mark))) {
            let range = self.range(path, at);
            match &c.fmt_change {
                Some(f) if body => self.letters = self.format(self.letters, (part, f.rev), fmt_revisions::char_diff(c), path, at),
                Some(f) => self.add(Sort::Format, f.rev, here, range.clone(), self.spot(path, part, f.rev)),
                None if self.goes_on(p, part, at, c) => {}
                None => self.letters = None,
            }
            self.words((c.ins, c.del), here, range);
        }
    }

    /// Words or a paragraph mark that somebody added, removed or moved.
    fn words(&mut self, (ins, del): (Option<u32>, Option<u32>), here: (usize, usize), at: Option<(Pos, Pos)>) {
        let Some(rev) = del.or(ins) else { return };
        let (added, removed) = (ins.map(|r| self.author(r)), del.map(|r| self.author(r)));
        if let Some(row) = self.by.last_mut() {
            row.ins.extend(added);
            row.del.extend(removed);
        }
        let doc = self.doc;
        let names: BTreeSet<&'a str> = [doc.move_name(ins), doc.move_name(del)].into_iter().flatten().collect();
        for name in &names {
            let i = *self.moves.entry(*name).or_insert(self.others.len());
            match self.others.get_mut(i) {
                // The other end may be where nobody can go.
                Some(o) => o.at = o.at.take().or_else(|| at.clone()),
                None => self.others.push(OtherChange { at: at.clone(), what: What::Move((*name).to_string()) }),
            }
        }
        if !names.is_empty() {
            return;
        }
        if self.place == Place::Separator {
            self.add(Sort::Words, rev, here, None, None);
        } else {
            self.words = true;
        }
    }

    fn table(&mut self, t: &'a Table, path: &mut Vec<u32>, depth: usize) {
        let first = self.para;
        // Each formatting change of the table, its rows and cells: whose it is and where.
        let mut formats: Vec<Format> = t.props.fmt_change.iter().map(|c| (Part::Table, path.clone(), c.rev)).collect();
        for (r, row) in t.rows.iter().enumerate() {
            path.push(r as u32);
            formats.extend(row.props.fmt_change.iter().map(|c| (Part::RowFormat, path.clone(), c.rev)));
            self.row(row, path, depth, &mut formats);
            path.pop();
        }
        // The whole table is one place: cells shaded together are one change.
        let all = (first, self.para.saturating_sub(1).max(first));
        for (part, path, rev) in formats {
            self.add(Sort::Format, rev, all, self.caret(&path, part), self.spot(&path, part, rev));
        }
    }

    fn row(&mut self, row: &'a Row, path: &mut Vec<u32>, depth: usize, formats: &mut Vec<Format>) {
        let first = self.para;
        self.by.push(By::default());
        for (c, cell) in row.cells.iter().enumerate() {
            path.push(c as u32);
            formats.extend(cell.props.fmt_change.iter().map(|x| (Part::Cell, path.clone(), x.rev)));
            self.blocks(&cell.blocks, path, depth.saturating_add(1));
            path.pop();
        }
        let by = self.by.pop().unwrap_or_default();
        let all = (first, self.para.saturating_sub(1).max(first));
        // A row goes with the words its author suggested in it; without any it is a change itself.
        let ins = row.props.ins.filter(|r| !by.ins.contains(self.author(*r)));
        let del = row.props.del.filter(|r| !by.del.contains(self.author(*r)));
        for rev in [ins, del].into_iter().flatten() {
            self.add(Sort::Row, rev, all, self.caret(path, Part::Row), self.spot(path, Part::Row, rev));
        }
        if let Some(outer) = self.by.last_mut() {
            outer.ins.extend(by.ins);
            outer.del.extend(by.del);
        }
    }

    /// The caret place nearest to the first block of the table, row or cell at `path`, which may
    /// be a table itself or nothing at all.
    fn caret(&self, path: &[u32], part: Part) -> Option<(Pos, Pos)> {
        let first: &[u32] = match part {
            Part::Cell => &[0],
            Part::RowFormat | Part::Row => &[0, 0],
            _ => &[0, 0, 0],
        };
        let at = self.doc.clamp(&self.pos(&[path, first].concat(), 0)?);
        Some((at.clone(), at))
    }

    /// The section that has no paragraph of its own: the document's last.
    fn last_section(&mut self, section: &SectionProps) {
        let Some(c) = &section.fmt_change else { return };
        let last = self.para.saturating_sub(1);
        let end = self.doc.end_of(StoryRef::Body);
        let spot = self.spot(&end.path.0, Part::LastSection, c.rev);
        self.add(Sort::Format, c.rev, (last, last), Some((end.clone(), end)), spot);
    }
}
