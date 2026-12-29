//! Page Setup for the whole document, one section, or some of its blocks (StarDocs 0073).
//!
//! Only the values given are written; every section keeps the rest of its own. Blocks in the
//! middle of a section get sections of their own without splitting a paragraph: the marks go on
//! whole paragraphs. [`plan`] is what [`apply`] would do, for a window that shows it first.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wordcraft_doc::para::{InlineObject, PAGE_BREAK, Wrap};
use wordcraft_doc::props::LineSpacing;
use wordcraft_doc::section::{HeaderSet, PageVAlign, SectionProps, SectionStart};
use wordcraft_doc::{Block, Document, Paragraph, Path, Pos, StoryRef, Table};

use super::{MAX_PAGE_SIDE, MIN_PAGE_SIDE, MIN_TEXT_ROOM};
use crate::{CmdError, CmdResult, CommandSpec, Session, p};

/// Lengths this close (points) are the same: what is shown rounded and typed back is no change.
pub const SAME: f32 = 0.06;
/// Why nothing is written when the document isn't the one the values were chosen for.
pub const STALE: &str = "The document has changed. Check the page and save again.";
/// Why margins that leave no room for text are refused.
pub const TOO_LARGE: &str = "The margins are too large for this page.";

/// The commands of this module.
pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("layout.pageInfo", "Page Settings", "Layout › Page Setup", |s, _| {
            serde_json::to_value(info(s)).map_err(|e| CmdError::Failed(e.to_string()))
        })
        .params(r#"{} → {"document", "revision", "mirror", "sections": [{"from", "to" (blocks), "pages": [first, last] | null, "wide", "paper": [short, long], "top", "bottom", "left", "right", "gutter", "valign"}], "selected": [from, to] | null, "table": [from, to] | null}"#)
        .pure(),
        CommandSpec::new("layout.applyPage", "Apply Page Settings", "Layout › Page Setup", run).params(
            r#"{"target": "document" | {"section": n} | {"blocks": [from, to]}, "patch": {"paper"?: [side, side] pt (each section keeps its orientation), "landscape"?: bool (the margins stay on their sides), "top"?: pt, "bottom"?: pt, "left"?: pt, "right"?: pt, "gutter"?: pt, "valign"?: "top|center|justify|bottom", "mirror"?: bool (the whole document)}, "document"?: id, "revision"?: n (refused when it isn't this one)} (writes only what is given; blocks in the middle of a section get sections of their own)"#,
        ),
    ]
}

/// What Page Setup changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    Document,
    /// Index into [`Document::sections`].
    Section(usize),
    /// Top-level body blocks, first and last.
    Blocks(usize, usize),
}

/// The values to write; what is `None` stays as it is in each section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Patch {
    /// Both sides, in any order: a wide page stays wide.
    pub paper: Option<[f32; 2]>,
    pub landscape: Option<bool>,
    pub top: Option<f32>,
    pub bottom: Option<f32>,
    pub left: Option<f32>,
    pub right: Option<f32>,
    pub gutter: Option<f32>,
    pub valign: Option<PageVAlign>,
    /// Mirror margins: a setting of the whole document.
    pub mirror: Option<bool>,
}

impl Patch {
    /// Whether every number is one a page can have.
    pub fn check(&self) -> Result<(), CmdError> {
        let side = |v: f32| v.is_finite() && (MIN_PAGE_SIDE - 0.2..=MAX_PAGE_SIDE + 0.2).contains(&v);
        let margin = |v: f32| v.is_finite() && (0.0..=MAX_PAGE_SIDE + 0.2).contains(&v);
        if !self.paper.into_iter().flatten().all(side) {
            return Err(CmdError::Params("paper: two sides of 7.2 to 1584 pt".into()));
        }
        if ![self.top, self.bottom, self.left, self.right, self.gutter].into_iter().flatten().all(margin) {
            return Err(CmdError::Params("margins: 0 to 1584 pt".into()));
        }
        Ok(())
    }

    /// `x` with these values. What is the same already keeps its exact number.
    pub fn on(&self, x: &SectionProps) -> SectionProps {
        let mut new = x.clone();
        self.write(&mut new);
        // An older tracked change of the page keeps what it held before; ours isn't part of it,
        // so rejecting that one must not take ours back.
        if new != *x
            && let Some(c) = &mut new.fmt_change
        {
            self.write(&mut c.old);
        }
        new
    }

    fn write(&self, x: &mut SectionProps) {
        let line = line_length(x);
        let wide = self.landscape.unwrap_or(x.page_w > x.page_h);
        let [a, b] = self.paper.map_or([x.page_w, x.page_h], |s| s.map(|v| v.clamp(MIN_PAGE_SIDE, MAX_PAGE_SIDE)));
        let sides = if wide { (a.max(b), a.min(b)) } else { (a.min(b), a.max(b)) };
        if (self.paper.is_some() || self.landscape.is_some()) && !(same(sides.0, x.page_w) && same(sides.1, x.page_h)) {
            (x.page_w, x.page_h) = sides;
            x.landscape = x.page_w > x.page_h;
        }
        for (to, v) in [
            (&mut x.margin_top, self.top),
            (&mut x.margin_bottom, self.bottom),
            (&mut x.margin_left, self.left),
            (&mut x.margin_right, self.right),
            (&mut x.gutter, self.gutter),
        ] {
            if let Some(v) = v.filter(|v| !same(*v, *to)) {
                *to = v;
            }
        }
        if let Some(v) = self.valign {
            x.valign = v;
        }
        // Columns of their own widths share the new line as they shared the old one.
        let k = line_length(x) / line;
        if !same(line_length(x), line) {
            for (w, gap) in &mut x.columns.widths {
                (*w, *gap) = (*w * k, *gap * k);
            }
        }
    }
}

pub(super) fn same(a: f32, b: f32) -> bool {
    (a - b).abs() <= SAME
}

/// How long the section's lines are over all its columns; turned text runs down the page.
pub fn line_length(x: &SectionProps) -> f32 {
    if x.text_direction.is_turned() { x.text_height() } else { x.text_width() }
}

/// The widest column of a section.
fn column_width(x: &SectionProps) -> f32 {
    let c = &x.columns;
    let widest = c.widths.iter().map(|w| w.0).fold(0.0, f32::max);
    if c.widths.len() > 1 {
        return widest;
    }
    let n = c.count.max(1) as f32;
    ((line_length(x) - c.space * (n - 1.0)) / n).max(1.0)
}

/// Whether the margins leave 1.27 cm for text each way (all of a page smaller than that).
pub fn fits(x: &SectionProps) -> bool {
    let room = |side: f32| MIN_TEXT_ROOM.min(side) - SAME;
    x.margin_left + x.margin_right + x.gutter <= x.page_w - room(x.page_w) && x.margin_top + x.margin_bottom <= x.page_h - room(x.page_h)
}

/// Whether two sections' pages have the same paper, the same way up.
fn same_paper(a: &SectionProps, b: &SectionProps) -> bool {
    same(a.page_w, b.page_w) && same(a.page_h, b.page_h)
}

fn same_margins(a: &SectionProps, b: &SectionProps) -> bool {
    same(a.margin_top, b.margin_top)
        && same(a.margin_bottom, b.margin_bottom)
        && same(a.margin_left, b.margin_left)
        && same(a.margin_right, b.margin_right)
        && same(a.gutter, b.gutter)
}

/// One stretch of the document that [`apply`] changes: blocks of one section, before and after.
#[derive(Clone, Debug)]
pub struct Piece {
    pub section: usize,
    pub blocks: RangeInclusive<usize>,
    pub old: SectionProps,
    pub new: SectionProps,
}

impl Piece {
    pub fn changes(&self) -> bool {
        self.old != self.new
    }

    /// Whether new paper or margins leave too little room for text: [`apply`] refuses.
    pub fn too_large(&self) -> bool {
        !fits(&self.new) && !(same_paper(&self.old, &self.new) && same_margins(&self.old, &self.new))
    }
}

/// What `patch` does to `target`, section by section; the sections it leaves alone are in it too.
pub fn plan(doc: &Document, target: Target, patch: &Patch) -> Vec<Piece> {
    let range = match target {
        Target::Blocks(a, b) => a..=b,
        _ => 0..=doc.body.len(),
    };
    let mut from = 0;
    let mut out = Vec::new();
    for (section, (end, x)) in doc.sections().into_iter().enumerate() {
        let blocks = from.max(*range.start())..=end.min(*range.end());
        from = end + 1;
        if blocks.is_empty() || matches!(target, Target::Section(i) if i != section) {
            continue;
        }
        out.push(Piece { section, blocks, old: x.clone(), new: patch.on(x) });
    }
    out
}

/// Pictures and tables that fit between the margins now and will not in `pieces`.
pub fn too_wide(doc: &Document, pieces: &[Piece]) -> (usize, usize) {
    let (mut pictures, mut tables) = (0, 0);
    for piece in pieces {
        let (old, new) = (column_width(&piece.old), column_width(&piece.new));
        if new >= old {
            continue;
        }
        let sticks_out = |w: f32| w <= old + 1.0 && w > new + 1.0;
        for block in doc.body.get(piece.blocks.clone()).unwrap_or_default() {
            match &**block {
                Block::Para(p) => {
                    let inline = |o: &&InlineObject| o.is_drawing() && o.frame().is_some_and(|(w, _, f)| f.wrap == Wrap::Inline && !f.hidden && sticks_out(w));
                    pictures += p.objects.iter().filter(inline).count();
                }
                Block::Table(t) => tables += usize::from(table_width(t, new).is_some_and(sticks_out)),
            }
        }
    }
    (pictures, tables)
}

/// A table's own width, `None` when it follows the room it gets.
fn table_width(t: &Table, room: f32) -> Option<f32> {
    if t.props.width_pct.is_some_and(|p| p > 0.0) || t.props.float.is_some() {
        return None;
    }
    let grid: f32 = t.grid.iter().sum();
    // The layout narrows a table without a width of its own when it is far too wide.
    t.props.width.filter(|w| *w > 0.0).or(Some(grid).filter(|w| t.props.fixed || *w <= room * 1.5))
}

// ----- What can be chosen -----

/// One section as [`info`] tells it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionInfo {
    pub from: usize,
    pub to: usize,
    /// Its first and last page, counted from 1; `None` when it starts no page of its own.
    pub pages: Option<(usize, usize)>,
    pub wide: bool,
    pub paper: [f32; 2],
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    pub gutter: f32,
    pub valign: PageVAlign,
}

/// The page settings of the document and what a change can go to.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub document: u64,
    pub revision: u64,
    pub mirror: bool,
    pub sections: Vec<SectionInfo>,
    /// Blocks of the selected text, when it is less than everything.
    pub selected: Option<(usize, usize)>,
    /// Blocks of the table the selection is in, with its caption.
    pub table: Option<(usize, usize)>,
}

pub fn info(s: &mut Session) -> Info {
    let pages = section_pages(s);
    let mut from = 0;
    let mut sections = Vec::new();
    for (i, (to, x)) in s.doc.sections().into_iter().enumerate() {
        sections.push(SectionInfo {
            from,
            to,
            pages: pages.get(i).copied().flatten(),
            wide: x.page_w > x.page_h,
            paper: [x.page_w.min(x.page_h), x.page_w.max(x.page_h)],
            top: x.margin_top,
            bottom: x.margin_bottom,
            left: x.margin_left,
            right: x.margin_right,
            gutter: x.gutter,
            valign: x.valign,
        });
        from = to + 1;
    }
    Info {
        document: s.document_id(),
        revision: s.rev(),
        mirror: s.doc.settings.mirror_margins,
        sections,
        selected: selected_blocks(s),
        table: selected_table(s),
    }
}

/// First and last page of each section, counted from 1.
pub fn section_pages(s: &mut Session) -> Vec<Option<(usize, usize)>> {
    let mut out = vec![None; s.doc.sections().len()];
    for (n, page) in s.layout().pages.iter().enumerate() {
        if let Some(at) = out.get_mut(page.section) {
            *at = Some((at.map_or(n + 1, |(first, _): (usize, usize)| first), n + 1));
        }
    }
    out
}

pub(super) fn top_block(p: &Pos) -> usize {
    p.path.0.first().copied().unwrap_or(0) as usize
}

/// The blocks "Selected text only" stands for: text selected in the main text, but not all of it,
/// and not only in one table.
pub fn selected_blocks(s: &Session) -> Option<(usize, usize)> {
    let (a, b) = s.sel.ordered();
    if s.sel.is_collapsed() || a.story != StoryRef::Body || b.story != StoryRef::Body || selected_table(s).is_some() {
        return None;
    }
    let (from, mut to) = (top_block(&a), top_block(&b));
    // A selection to the start of a paragraph took the line before it, not that one.
    if to > from && b.off == 0 && b.path.depth() == 0 {
        to -= 1;
    }
    let (from, to) = widen(&s.doc, from, to);
    (from > 0 || to + 1 < s.doc.body.len()).then_some((from, to))
}

/// The blocks "This table only" stands for.
pub fn selected_table(s: &Session) -> Option<(usize, usize)> {
    let (a, b) = s.sel.ordered();
    let i = top_block(&a);
    let inside = a.story == StoryRef::Body && b.story == StoryRef::Body && a.path.depth() > 0 && b.path.depth() > 0;
    if !inside || i != top_block(&b) || !is_table(&s.doc, i) {
        return None;
    }
    let (above, below) = captions(&s.doc, i);
    Some(widen(&s.doc, i - usize::from(above), i + usize::from(below)))
}

fn para(doc: &Document, i: usize) -> Option<&Paragraph> {
    doc.body.get(i).and_then(|b| b.as_para())
}

fn is_table(doc: &Document, i: usize) -> bool {
    doc.body.get(i).is_some_and(|b| b.as_table().is_some())
}

/// A paragraph that shows nothing: no text and no objects, a page break at the most.
fn is_blank(doc: &Document, i: usize) -> bool {
    para(doc, i).is_some_and(|p| p.text.chars().all(|c| c == PAGE_BREAK || c == ' '))
}

/// Whether table `i` has a caption of its own directly above and below it. In a row of tables
/// with captions, the first one tells on which side they stand.
fn captions(doc: &Document, i: usize) -> (bool, bool) {
    let cap = |i: usize| para(doc, i).and_then(|p| p.props.style.as_deref()).is_some_and(|id| doc.styles.chain(id).iter().any(|s| s.id == "Caption"));
    let before = |i: usize, n: usize| i.checked_sub(n);
    let mut first = i;
    while let Some(j) = before(first, 2).filter(|j| cap(j + 1) && is_table(doc, *j)) {
        first = j;
    }
    let above = before(first, 1).is_some_and(cap);
    (above && before(i, 1).is_some_and(cap), cap(i + 1) && !(above && is_table(doc, i + 2)))
}

/// `from..=to` with the blank paragraphs that would otherwise be left alone on a page: those
/// between it and its section's start or end, and one after a table, which carries the mark.
fn widen(doc: &Document, mut from: usize, mut to: usize) -> (usize, usize) {
    let mut start = 0;
    for (end, _) in doc.sections() {
        if start <= from && from <= end && (start..from).all(|i| is_blank(doc, i)) {
            from = start;
        }
        if start <= to && to <= end {
            if (to + 1..=end).all(|i| is_blank(doc, i)) {
                to = end;
            } else if is_table(doc, to) && is_blank(doc, to + 1) {
                to += 1;
            }
            break;
        }
        start = end + 1;
    }
    (from, to)
}

// ----- Writing -----

#[derive(Deserialize)]
struct Params {
    target: Target,
    #[serde(default)]
    patch: Patch,
}

/// Refuses when `document` or `revision` is given and isn't this one.
pub(crate) fn refuse_other(s: &Session, v: &Value) -> Result<(), CmdError> {
    let other = |key: &str, now: u64| p::u64(v, key).is_some_and(|x| x != now);
    if other("document", s.document_id()) || other("revision", s.rev()) {
        return Err(CmdError::Failed(STALE.into()));
    }
    Ok(())
}

fn run(s: &mut Session, v: &Value) -> CmdResult {
    let q: Params = serde_json::from_value(v.clone()).map_err(|e| CmdError::Params(e.to_string()))?;
    refuse_other(s, v)?;
    let changed = apply(s, q.target, &q.patch)?;
    Ok(json!({"changed": changed, "sections": s.doc.sections().len()}))
}

/// Writes `patch` to `target`; whether anything changed. Everything is checked first.
pub fn apply(s: &mut Session, target: Target, patch: &Patch) -> Result<bool, CmdError> {
    patch.check()?;
    match target {
        Target::Section(i) if i >= s.doc.sections().len() => return Err(CmdError::Params(format!("no section {i}"))),
        Target::Blocks(a, b) if a > b || b >= s.doc.body.len() => return Err(CmdError::Params(format!("no blocks {a} to {b}"))),
        _ => {}
    }
    let pieces: Vec<Piece> = plan(&s.doc, target, patch).into_iter().filter(Piece::changes).collect();
    if pieces.iter().any(Piece::too_large) {
        return Err(CmdError::Failed(TOO_LARGE.into()));
    }
    let mirror = patch.mirror.filter(|on| *on != s.doc.settings.mirror_margins);
    if let Some(on) = mirror {
        s.doc.settings.mirror_margins = on;
    }
    if let (Target::Blocks(..), Some(first), Some(last)) = (target, pieces.first(), pieces.last()) {
        // The end first: the start doesn't move by it.
        let (from, to) = (*first.blocks.start(), *last.blocks.end());
        let to = cut_after(s, to)?;
        let (from, to) = cut_before(s, from, to)?;
        drop_breaks(s, from, to)?;
        write(s, |start, end| start >= from && end <= to, patch);
    } else {
        let sections: Vec<usize> = pieces.iter().map(|x| x.section).collect();
        let ends: Vec<usize> = s.doc.sections().iter().enumerate().filter(|(i, _)| sections.contains(i)).map(|(_, (end, _))| *end).collect();
        write(s, |_, end| ends.contains(&end), patch);
    }
    Ok(!pieces.is_empty() || mirror.is_some())
}

/// Writes `patch` to the sections `of` picks by their first and last block. A section that
/// starts on the page of the one before can't have other paper or margins there: where they come
/// to differ it starts on the next page.
fn write(s: &mut Session, of: impl Fn(usize, usize) -> bool, patch: &Patch) {
    let old: Vec<(usize, SectionProps)> = s.doc.sections().into_iter().map(|(end, x)| (end, x.clone())).collect();
    let mut start = 0;
    let mut new = Vec::with_capacity(old.len());
    for (end, x) in &old {
        new.push(if of(start, *end) { patch.on(x) } else { x.clone() });
        start = end + 1;
    }
    for i in 1..new.len() {
        let [(_, a0), (_, b0)] = &old[i - 1..=i] else { continue };
        let [a, b] = &new[i - 1..=i] else { continue };
        let differ = (same_paper(a0, b0) && !same_paper(a, b)) || (same_margins(a0, b0) && !same_margins(a, b));
        if differ && matches!(b0.start, SectionStart::Continuous | SectionStart::NextColumn) {
            new[i].start = SectionStart::NextPage;
        }
    }
    for ((end, x), new) in old.iter().zip(new) {
        if *x != new {
            *s.doc.section_mut(*end) = new;
        }
    }
}

/// The settings of a piece that follows another of the same section: the numbers run on, the
/// first page's header stays on the first page, and headers and footers are the ones before.
fn later(x: &SectionProps) -> SectionProps {
    SectionProps {
        start: SectionStart::NextPage,
        page_num_start: None,
        title_page: false,
        headers: HeaderSet::default(),
        footers: HeaderSet::default(),
        fmt_change: None,
        ..x.clone()
    }
}

/// Ends a section at block `i`, which must be a paragraph: the part up to it keeps the section's
/// settings as they are, what follows is a later piece.
fn cut(s: &mut Session, i: usize) -> Result<(), CmdError> {
    let whole = s.doc.section_mut(i);
    let next = later(whole);
    let first = std::mem::replace(whole, next);
    s.doc.para_mut(StoryRef::Body, &Path::top(i))?.section = Some(Box::new(first));
    Ok(())
}

fn ends_section(s: &Session, i: usize) -> bool {
    s.doc.sections().iter().any(|(end, _)| *end == i)
}

/// A section ends with block `to`: the block its mark is on.
fn cut_after(s: &mut Session, mut to: usize) -> Result<usize, CmdError> {
    if ends_section(s, to) {
        return Ok(to);
    }
    if is_table(&s.doc, to) {
        to += 1;
        insert_thin(s, to)?;
    }
    // Break by hand right after it: the next section starts a page anyway.
    strip(s, to + 1, false)?;
    cut(s, to)?;
    Ok(to)
}

/// A section starts with block `from`: where the range is after that.
fn cut_before(s: &mut Session, from: usize, to: usize) -> Result<(usize, usize), CmdError> {
    let Some(before) = from.checked_sub(1).filter(|i| !ends_section(s, *i)) else { return Ok((from, to)) };
    if is_table(&s.doc, before) {
        insert_thin(s, from)?;
        cut(s, from)?;
        return Ok((from + 1, to + 1));
    }
    let mut i = before;
    loop {
        strip(s, i, true)?;
        if !is_blank(&s.doc, i) || i == 0 || ends_section(s, i - 1) || is_table(&s.doc, i - 1) {
            break;
        }
        i -= 1;
    }
    cut(s, before)?;
    Ok((from, to))
}

/// Page breaks by hand that begin or end `from..=to` would leave an empty page.
fn drop_breaks(s: &mut Session, from: usize, to: usize) -> Result<(), CmdError> {
    for i in from..=to {
        strip(s, i, false)?;
        if !is_blank(&s.doc, i) {
            break;
        }
    }
    for i in (from..=to).rev() {
        strip(s, i, true)?;
        if !is_blank(&s.doc, i) {
            break;
        }
    }
    Ok(())
}

/// Takes the page breaks at the end (or the start) of paragraph `i` out.
fn strip(s: &mut Session, i: usize, end: bool) -> Result<(), CmdError> {
    let Some(p) = para(&s.doc, i) else { return Ok(()) };
    let len = p.text.len();
    let (a, b) = if end { (p.text.trim_end_matches(PAGE_BREAK).len(), len) } else { (0, len - p.text.trim_start_matches(PAGE_BREAK).len()) };
    if a == b {
        return Ok(());
    }
    s.doc.para_mut(StoryRef::Body, &Path::top(i))?.delete(a, b)?;
    move_selection(s, |pos| {
        if pos.path.depth() == 0 && top_block(pos) == i && pos.off > a {
            pos.off = pos.off.saturating_sub(b - a).max(a);
        }
    });
    Ok(())
}

/// A paragraph 1 pt high at `i`, to carry a section's mark next to a table.
fn insert_thin(s: &mut Session, i: usize) -> Result<(), CmdError> {
    let mut thin = Paragraph::new();
    thin.props.space_before = Some(0.0);
    thin.props.space_after = Some(0.0);
    thin.props.line_spacing = Some(LineSpacing::Exactly(1.0));
    thin.mark.size = Some(1.0);
    s.doc.insert_block(StoryRef::Body, &Path::top(i), Block::Para(thin))?;
    move_selection(s, |pos| {
        if let Some(block) = pos.path.0.first_mut().filter(|b| **b as usize >= i) {
            *block = block.saturating_add(1);
        }
    });
    Ok(())
}

fn move_selection(s: &mut Session, f: impl Fn(&mut Pos)) {
    for pos in [&mut s.sel.anchor, &mut s.sel.focus] {
        if pos.story == StoryRef::Body {
            f(pos);
        }
    }
}

#[cfg(test)]
mod tests;
