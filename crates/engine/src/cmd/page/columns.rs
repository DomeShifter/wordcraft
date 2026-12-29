//! Columns as a patch: only what was given is written, in each section on its own (StarDocs 631).
//!
//! [`plan`] is what [`apply`] would do, for a window that shows it first.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wordcraft_doc::StoryRef;
use wordcraft_doc::section::{Columns, SectionProps};

use super::apply::{SAME, line_length, refuse_other, same, top_block};
use super::{selection_sectionable, selection_to_sections};
use crate::{CmdError, CmdResult, Session};

/// The narrowest a column can be made, points.
pub const LEAST: f32 = 18.0;
/// The widest space between two columns, points.
pub const MOST_SPACE: f32 = 300.0;
/// The most columns that can be asked for; a file may have more.
pub const MOST: u32 = 12;
/// Why columns that are too wide, or get too narrow, are refused.
pub const DONT_FIT: &str = "The columns don't fit on this page.";

/// What the columns are set for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Apply {
    /// Every section the selection is in.
    Section,
    /// The selected text, which gets sections of its own.
    Selection,
    Document,
}

/// The values to write; what is `None` stays as it is in each section.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct ColumnsPatch {
    /// This many columns of the same width.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// The space between equal columns. Columns with widths of their own keep their spaces.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<f32>,
    /// A line between the columns.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separator: Option<bool>,
    /// Each column's width and the space after it: as many columns as there are widths.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widths: Option<Vec<(f32, f32)>>,
}

/// Whether the columns are all as wide and as far apart, also where the file gives each its width.
pub fn is_even(c: &Columns) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    let Some((first, _)) = c.widths.split_first() else { return true };
    let spaces = c.widths.split_last().map_or(&[][..], |(_, before)| before);
    c.widths.len() < 2 || (c.widths.iter().all(|w| near(w.0, first.0)) && spaces.iter().all(|w| near(w.1, first.1)))
}

/// The space between the columns: the first one, where they differ.
pub fn space_of(c: &Columns) -> f32 {
    c.widths.first().filter(|_| c.widths.len() > 1).map_or(c.space, |w| w.1)
}

impl ColumnsPatch {
    /// Whether every number is one that columns can have.
    pub fn check(&self) -> Result<(), CmdError> {
        let space = |v: f32| v.is_finite() && (0.0..=MOST_SPACE).contains(&v);
        if self.count.is_some_and(|n| !(1..=MOST).contains(&n)) {
            return Err(CmdError::Params("columns must be 1–12".into()));
        }
        if !self.space.is_none_or(space) {
            return Err(CmdError::Params("space: 0 to 300 pt".into()));
        }
        if let Some(w) = &self.widths
            && (!(1..=MOST as usize).contains(&w.len()) || !w.iter().all(|(w, sp)| w.is_finite() && *w >= LEAST - SAME && space(*sp)))
        {
            return Err(CmdError::Params("widths: [[width, space after], …], 1–12 columns of at least 18 pt with 0–300 pt after them".into()));
        }
        Ok(())
    }

    /// `x` with these values. What is the same already keeps its exact number.
    pub fn on(&self, x: &SectionProps) -> SectionProps {
        let mut new = x.clone();
        self.write(&mut new.columns);
        // An older tracked change of the page isn't about these columns: rejecting it keeps them.
        if new != *x
            && let Some(c) = &mut new.fmt_change
        {
            self.write(&mut c.old.columns);
        }
        new
    }

    fn write(&self, c: &mut Columns) {
        if let Some(on) = self.separator {
            c.separator = on;
        }
        match &self.widths {
            Some(w) if w.len() > 1 => {
                let there = c.widths.len() == w.len() && c.widths.iter().zip(w).all(|(a, b)| same(a.0, b.0) && same(a.1, b.1));
                if !there {
                    c.space = w.first().map_or(c.space, |w| w.1);
                    c.widths.clone_from(w);
                }
                c.count = w.len() as u32;
                return;
            }
            Some(_) => equal(c, 1),
            None => {}
        }
        if let Some(n) = self.count.filter(|n| *n != c.count || !is_even(c)) {
            equal(c, n);
        }
        if let Some(v) = self.space.filter(|v| is_even(c) && !same(*v, space_of(c))) {
            let n = c.count;
            equal(c, n);
            c.space = v;
        }
    }
}

/// `n` columns of the same width, as far apart as the first two were. The line between them goes
/// with the others: it would turn up again, unasked for, with a later second column.
fn equal(c: &mut Columns, n: u32) {
    if n < 2 {
        c.separator = false;
    }
    c.space = space_of(c);
    c.widths.clear();
    c.count = n;
}

/// One section that the columns are set for, before and after.
#[derive(Clone, Debug)]
pub struct Piece {
    pub section: usize,
    pub old: SectionProps,
    pub new: SectionProps,
}

impl Piece {
    pub fn changes(&self) -> bool {
        self.old != self.new
    }

    /// Whether the columns this makes have room: a file's own that stay as they are aren't asked.
    pub fn fits(&self) -> bool {
        let (old, new) = (&self.old.columns, &self.new.columns);
        old.count == new.count && old.space == new.space && old.widths == new.widths || fit(new, line_length(&self.new))
    }
}

/// Whether the columns fit lines of `room` points and none is too narrow.
pub fn fit(c: &Columns, room: f32) -> bool {
    if c.count <= 1 {
        return true;
    }
    if let Some(((last, _), before)) = c.widths.split_last().filter(|(_, before)| !before.is_empty()) {
        let all = before.iter().map(|(w, sp)| w + sp).sum::<f32>() + last;
        return all <= room + 1.0 && c.widths.iter().all(|(w, _)| *w >= LEAST - SAME);
    }
    let n = c.count as f32;
    (room - c.space * (n - 1.0)) / n >= LEAST - SAME
}

/// The sections the selection is in. One that ends at the very start of a section has nothing of it.
pub fn touched(s: &Session) -> std::ops::RangeInclusive<usize> {
    let (a, b) = s.sel.ordered();
    if a.story != StoryRef::Body || b.story != StoryRef::Body {
        let i = super::section_index_of_focus(s);
        return i..=i;
    }
    let (first, mut last) = (s.doc.section_index_of(top_block(&a)), s.doc.section_index_of(top_block(&b)));
    if last > first && b.off == 0 && b.path.depth() == 0 && s.doc.section_index_of(top_block(&b).saturating_sub(1)) < last {
        last -= 1;
    }
    first..=last
}

/// What `patch` does, section by section; the sections it leaves alone are in it too.
pub fn plan(s: &Session, apply: Apply, patch: &ColumnsPatch) -> Vec<Piece> {
    let all = s.doc.sections();
    let range = if apply == Apply::Document { 0..=all.len().saturating_sub(1) } else { touched(s) };
    let piece = |(section, (_, x)): (usize, (usize, &SectionProps))| Piece { section, old: x.clone(), new: patch.on(x) };
    all.into_iter().enumerate().filter(|(i, _)| range.contains(i)).map(piece).collect()
}

/// Writes `patch`; whether anything changed. Everything is checked first.
pub fn apply(s: &mut Session, apply: Apply, patch: &ColumnsPatch) -> Result<bool, CmdError> {
    patch.check()?;
    if apply == Apply::Selection && !selection_sectionable(s) {
        return Err(CmdError::Params("selected text in the main text, outside tables, is needed".into()));
    }
    let pieces = plan(s, apply, patch);
    if !pieces.iter().all(Piece::fits) {
        return Err(CmdError::Failed(DONT_FIT.into()));
    }
    if !pieces.iter().any(Piece::changes) {
        return Ok(false);
    }
    if apply == Apply::Selection {
        selection_to_sections(s)?;
    }
    for piece in plan(s, apply, patch).into_iter().filter(Piece::changes) {
        if let Some(end) = s.doc.sections().get(piece.section).map(|(end, _)| *end) {
            *s.doc.section_mut(end) = piece.new;
        }
    }
    Ok(true)
}

#[derive(Deserialize)]
struct Params {
    apply: Option<Apply>,
    patch: ColumnsPatch,
}

/// `layout.columns` with a `patch`.
pub(super) fn run(s: &mut Session, v: &Value) -> CmdResult {
    let q: Params = serde_json::from_value(v.clone()).map_err(|e| CmdError::Params(e.to_string()))?;
    refuse_other(s, v)?;
    let to = q.apply.unwrap_or(if selection_sectionable(s) { Apply::Selection } else { Apply::Section });
    let changed = apply(s, to, &q.patch)?;
    Ok(json!({"changed": changed, "sections": s.doc.sections().len()}))
}

#[cfg(test)]
mod tests;
