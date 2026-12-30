//! What is still open of the tracked changes in the whole document (StarDocs card 497): the one
//! count the Comments pane, Accept all / Reject all and a public link's reader go by.
//!
//! The suggestions of the text itself are cards ([`super::suggestion_groups`]). Everything else is
//! counted beside them: formatting (of letters, paragraph marks, paragraphs, sections, tables, rows
//! and cells), a changed list number, a table row without suggested text of its author, a moved
//! passage, and all changes in headers, footers, notes, text boxes, comments and note separators.
//!
//! It walks what [`super::changes`]'s `resolve_all` settles, to the same depth of nested tables, so it is
//! empty exactly when Accept all would leave the content as it is. Revisions nothing refers to
//! any more don't count.
//!
//! What one command did in one place is one change: marks of the same person, moment and sort in
//! touching paragraphs, or in one table, are counted together; both ends of a move too.

use std::collections::{BTreeMap, BTreeSet};

use wordcraft_doc::section::SectionProps;
use wordcraft_doc::{Block, Blocks, Document, Paragraph, Path, Pos, Row, StoryRef, Table};

use super::{Suggestion, suggestion_groups};
use crate::{Selection, Session};

/// Containers in tables nested deeper than this aren't settled (`fmt_revisions`), nor are the
/// paragraphs there (`Document::para_paths`).
const MAX_DEPTH: usize = 16;

/// Everything Accept all would settle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpenChanges {
    /// The suggestions in the text, one card each, in reading order.
    pub cards: Vec<Suggestion>,
    /// Every other change.
    pub others: Vec<OtherChange>,
    /// The place of each story a reader sees in the reading order.
    order: BTreeMap<StoryRef, usize>,
}

/// A change without a card.
#[derive(Clone, Debug, PartialEq)]
pub struct OtherChange {
    /// Where it is; `None` where nobody can go: a header no page shows, a comment's text, the line
    /// above the notes.
    pub at: Option<(Pos, Pos)>,
}

impl OpenChanges {
    /// How many changes are open.
    pub fn total(&self) -> usize {
        self.cards.len().saturating_add(self.others.len())
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty() && self.others.is_empty()
    }

    /// Whether [`Self::next_other`] has anywhere to go.
    pub fn has_place(&self) -> bool {
        self.others.iter().any(|o| o.at.is_some())
    }

    /// The first change without a card after `sel` in reading order, else the first of all.
    pub fn next_other(&self, sel: &Selection) -> Option<(Pos, Pos)> {
        let key = |(a, b): &(Pos, Pos)| self.order.get(&a.story).map(|i| (*i, a.path.clone(), a.off, b.path.clone(), b.off));
        let here = key(&sel.ordered());
        let mut places: Vec<_> = self.others.iter().filter_map(|o| o.at.as_ref()).filter_map(|at| key(at).map(|k| (k, at))).collect();
        places.sort();
        let next = here.and_then(|h| places.iter().find(|(k, _)| *k > h));
        next.or(places.first()).map(|(_, at)| (*at).clone())
    }
}

/// Select the next change without a card; false when there is none to go to.
pub fn go_to_next_other(s: &mut Session, open: &OpenChanges) -> bool {
    let Some((anchor, focus)) = open.next_other(&s.sel) else { return false };
    s.sel = Selection { anchor, focus };
    s.clamp_selection();
    true
}

/// The open changes of the whole document. It reads every paragraph: keep the answer for as long
/// as the document stays the same.
pub fn open_changes(s: &Session) -> OpenChanges {
    let doc = &s.doc;
    let order: BTreeMap<StoryRef, usize> = doc.shown_stories().into_iter().enumerate().map(|(i, st)| (st, i)).collect();
    let mut walk = Walk {
        doc,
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
            walk.others.extend(groups.map(|g| OtherChange { at: shown.then_some((g.start, g.end)) }));
        }
    }
    for sep in [&doc.footnote_separators, &doc.endnote_separators] {
        for blocks in [&sep.separator, &sep.continuation_separator, &sep.continuation_notice].into_iter().flatten() {
            walk.start(Place::Separator);
            walk.blocks(blocks, &mut Vec::new(), 0);
        }
    }
    OpenChanges { cards, others: walk.others, order }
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

/// Who added and who removed words.
#[derive(Default)]
struct By<'a> {
    ins: BTreeSet<&'a str>,
    del: BTreeSet<&'a str>,
}

struct Walk<'a> {
    doc: &'a Document,
    others: Vec<OtherChange>,
    /// The last paragraph of the latest change of each sort, person and moment here.
    latest: BTreeMap<(Sort, &'a str, &'a str), usize>,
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

    /// A change of revision `rev` in the paragraphs `first..=last`.
    fn add(&mut self, sort: Sort, rev: u32, (first, last): (usize, usize), at: Option<(Pos, Pos)>) {
        let date = self.doc.revisions.get(rev as usize).map_or("", |r| r.date.as_str());
        let key = (sort, self.author(rev), date);
        if let Some(end) = self.latest.get_mut(&key).filter(|end| first <= end.saturating_add(1)) {
            *end = last.max(*end);
            return;
        }
        self.latest.insert(key, last);
        self.others.push(OtherChange { at });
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
            self.add(Sort::Format, c.rev, here, self.range(path, (len, len)));
        }
        if self.place == Place::Separator && depth > 0 {
            return;
        }
        let numbering = p.props.num_change.as_ref().map(|c| c.rev);
        for rev in p.props.fmt_change.as_ref().map(|c| c.rev).into_iter().chain(numbering) {
            self.add(Sort::Format, rev, here, self.range(path, (0, len)));
        }
        let runs = p.run_ranges().filter(|(r, _)| r.start < r.end).map(|(r, c)| ((r.start, r.end), c));
        for (at, c) in runs.chain(std::iter::once(((len, len), &p.mark))) {
            let at = self.range(path, at);
            if let Some(f) = &c.fmt_change {
                self.add(Sort::Format, f.rev, here, at.clone());
            }
            self.words((c.ins, c.del), here, at);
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
                None => self.others.push(OtherChange { at: at.clone() }),
            }
        }
        if !names.is_empty() {
            return;
        }
        if self.place == Place::Separator {
            self.add(Sort::Words, rev, here, None);
        } else {
            self.words = true;
        }
    }

    fn table(&mut self, t: &'a Table, path: &mut Vec<u32>, depth: usize) {
        let first = self.para;
        path.push(0);
        // Each formatting change of the table, its rows and cells, and the block it starts at.
        let mut formats: Vec<(u32, Vec<u32>)> = t.props.fmt_change.iter().map(|c| (c.rev, cell_start(path, 0))).collect();
        path.pop();
        for (r, row) in t.rows.iter().enumerate() {
            path.push(r as u32);
            formats.extend(row.props.fmt_change.iter().map(|c| (c.rev, cell_start(path, 0))));
            self.row(row, path, depth, &mut formats);
            path.pop();
        }
        // The whole table is one place: cells shaded together are one change.
        let all = (first, self.para.saturating_sub(1).max(first));
        for (rev, start) in formats {
            self.add(Sort::Format, rev, all, self.caret(&start));
        }
    }

    fn row(&mut self, row: &'a Row, path: &mut Vec<u32>, depth: usize, formats: &mut Vec<(u32, Vec<u32>)>) {
        let first = self.para;
        self.by.push(By::default());
        for (c, cell) in row.cells.iter().enumerate() {
            formats.extend(cell.props.fmt_change.iter().map(|x| (x.rev, cell_start(path, c))));
            path.push(c as u32);
            self.blocks(&cell.blocks, path, depth.saturating_add(1));
            path.pop();
        }
        let by = self.by.pop().unwrap_or_default();
        let all = (first, self.para.saturating_sub(1).max(first));
        // A row goes with the words its author suggested in it; without any it is a change itself.
        let ins = row.props.ins.filter(|r| !by.ins.contains(self.author(*r)));
        let del = row.props.del.filter(|r| !by.del.contains(self.author(*r)));
        for rev in [ins, del].into_iter().flatten() {
            self.add(Sort::Row, rev, all, self.caret(&cell_start(path, 0)));
        }
        if let Some(outer) = self.by.last_mut() {
            outer.ins.extend(by.ins);
            outer.del.extend(by.del);
        }
    }

    /// The nearest caret place to `path`, which may hold a table or nothing at all.
    fn caret(&self, path: &[u32]) -> Option<(Pos, Pos)> {
        let at = self.doc.clamp(&self.pos(path, 0)?);
        Some((at.clone(), at))
    }

    /// The section that has no paragraph of its own: the document's last.
    fn last_section(&mut self, section: &SectionProps) {
        let Some(c) = &section.fmt_change else { return };
        let last = self.para.saturating_sub(1);
        let end = self.doc.end_of(StoryRef::Body);
        self.add(Sort::Format, c.rev, (last, last), Some((end.clone(), end)));
    }
}

/// The first block of cell `cell` of the row at `row`.
fn cell_start(row: &[u32], cell: usize) -> Vec<u32> {
    [row, &[cell as u32, 0]].concat()
}
