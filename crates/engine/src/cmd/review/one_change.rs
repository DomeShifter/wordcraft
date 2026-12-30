//! Accept or Reject one change (StarDocs card 497): the one "Go to" or "Next suggestion" shows, or
//! the one at the selection. Only that person's marks of that kind are settled; whatever else is
//! open in the same place stays open.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use wordcraft_doc::props::PropChange;
use wordcraft_doc::{Paragraph, Path, Pos, StoryRef};

use super::cards::Card;
use super::open_changes::{Part, Spot, What, open_changes};
use super::{Suggestion, fmt_revisions, rows, suggestion_at, suggestion_groups, suggestions};
use crate::cmd::moves;
use crate::{CmdError, Selection, Session};

/// One change that is open, and where the caret goes once it is settled.
pub(super) struct Found {
    start: Pos,
    what: What,
}

impl Found {
    fn words(g: &Suggestion) -> Found {
        Found { start: g.start.clone(), what: What::Words(Box::new(g.clone())) }
    }

    pub(super) fn card(card: Card<'_>) -> Found {
        match card {
            Card::Words(g) => Found::words(g),
            Card::Format(f) => Found { start: f.start.clone(), what: f.change.what.clone() },
        }
    }
}

/// The change Accept and Reject mean: what "Go to" or "Next suggestion" selected while it is still
/// selected; else the suggested words at the caret or around the selection; else a move, then the
/// innermost other change at the caret; else the first change in the selection.
pub(super) fn at_selection(s: &Session) -> Option<Found> {
    let open = open_changes(s);
    let (a, b) = s.sel.ordered();
    if let Some((sel, change)) = s.shown_change.as_deref()
        && *sel == s.sel
        && open.without_words().any(|o| o == change)
    {
        return Some(Found { start: a, what: change.what.clone() });
    }
    let words = suggestion_groups(s, a.story);
    let caret = a == b;
    let at = if caret { suggestion_at(&words, &a, true) } else { None }.or_else(|| suggestion_at(&words, &a, false));
    // A selection counts only when it lies inside the suggestion.
    if let Some(g) = at.and_then(|i| words.get(i)).filter(|g| caret || (g.start <= a && b <= g.end)) {
        return Some(Found::words(g));
    }
    let story = a.story;
    let marks: Vec<(&What, &Spot)> = open
        .without_words()
        .filter_map(|o| if let What::Marks(spots) = &o.what { Some((&o.what, spots)) } else { None })
        .flat_map(|(what, spots)| spots.iter().filter(move |x| x.story == story).map(move |x| (what, x)))
        .collect();
    if caret {
        return at_caret(s, a, &marks);
    }
    if let Some(o) = open.without_words().find(|o| o.at.as_ref().is_some_and(|(x, y)| *x == a && *y == b)) {
        return Some(Found { start: a, what: o.what.clone() });
    }
    in_selection(s, (&a, &b), &words, &marks)
}

fn len_at(s: &Session, story: StoryRef, path: &Path) -> usize {
    s.doc.para(story, path).map_or(0, Paragraph::len)
}

fn at_caret(s: &Session, at: Pos, marks: &[(&What, &Spot)]) -> Option<Found> {
    let at_end = at.off == len_at(s, at.story, &at.path);
    if let Some(name) = moves::names_in(s, &at, &at, at_end.then_some(&at.path)).pop_first() {
        return Some(Found { start: at, what: What::Move(name) });
    }
    let here = |x: &Spot| match x.part {
        Part::Letters(from, to) => x.path == at.path && from <= at.off && at.off <= to,
        Part::Paragraph | Part::Numbering => x.path == at.path,
        Part::Mark | Part::Section | Part::LastSection => x.path == at.path && at_end,
        Part::Cell | Part::RowFormat | Part::Row | Part::Table => at.path.0.starts_with(&x.path.0),
    };
    let (what, _) = marks.iter().filter(|(_, x)| here(x)).min_by_key(|(_, x)| (Reverse(x.path.0.len()), x.part))?;
    Some(Found { what: (*what).clone(), start: at })
}

/// The first change in the selection `a..b`: words, moves and formatted letters go before what
/// belongs to a whole paragraph, and that before the cells, rows and tables around the selection.
fn in_selection(s: &Session, (a, b): (&Pos, &Pos), words: &[Suggestion], marks: &[(&What, &Spot)]) -> Option<Found> {
    let mut found = Vec::new();
    if let Some(g) = words.iter().find(|g| g.start < *b && *a < g.end) {
        found.push(((0, Reverse(0), g.start.clone().max(a.clone()), 0), Found::words(g)));
    }
    if let Some((start, name)) = first_move(s, a, b) {
        found.push(((0, Reverse(0), start.clone(), 1), Found { start, what: What::Move(name) }));
    }
    let paras = s.doc.para_paths_in(a, b);
    for (what, x) in marks {
        let pos = |off| Pos { story: x.story, path: x.path.clone(), off };
        let end = || pos(len_at(s, x.story, &x.path));
        let (class, start) = match x.part {
            Part::Letters(from, to) if pos(from) < *b && *a < pos(to) => (0, pos(from).max(a.clone())),
            Part::Paragraph | Part::Numbering if paras.contains(&x.path) => (1, pos(0)),
            Part::Mark | Part::Section | Part::LastSection if paras.contains(&x.path) && *a <= end() && end() <= *b => (1, end()),
            Part::Cell | Part::RowFormat | Part::Row | Part::Table if paras.iter().any(|p| p.0.starts_with(&x.path.0)) => (2, a.clone()),
            _ => continue,
        };
        // Of the containers the innermost goes first.
        let depth = if class == 2 { x.path.0.len() } else { 0 };
        found.push(((class, Reverse(depth), start.clone(), 2), Found { start, what: (*what).clone() }));
    }
    // The first of equals: in the order of the document.
    found.into_iter().min_by(|(x, _), (y, _)| x.cmp(y)).map(|(_, f)| f)
}

/// The first moved text or paragraph mark in `a..b`, and the name of its move.
fn first_move(s: &Session, a: &Pos, b: &Pos) -> Option<(Pos, String)> {
    for path in s.doc.paths_between(a, b) {
        let Some(p) = s.doc.para(a.story, &path) else { continue };
        let from = if path == a.path { a.off } else { 0 };
        let to = if path == b.path { b.off } else { p.len() };
        let runs = p.run_ranges().filter(|(r, _)| r.end > from && r.start < to).map(|(r, c)| (r.start.max(from), c));
        let mark = (path != b.path).then_some((p.len(), &p.mark));
        for (off, c) in runs.chain(mark) {
            if let Some(name) = s.doc.move_name(c.ins).or_else(|| s.doc.move_name(c.del)) {
                return Some((Pos { story: a.story, path: path.clone(), off }, name.to_string()));
            }
        }
    }
    None
}

/// Accept or reject `found`; the caret goes to where it was.
pub(super) fn settle(s: &mut Session, found: Found, accept: bool) -> Result<(), CmdError> {
    match found.what {
        What::Words(g) => suggestions::resolve(s, &g, accept)?,
        What::Move(name) => moves::resolve(s, &BTreeSet::from([name]), accept)?,
        What::Marks(mut spots) => {
            // From the end back, inner tables before the row around them: a row that goes changes
            // no place still to come.
            spots.sort_by(|x, y| y.path.cmp(&x.path));
            for x in &spots {
                settle_spot(s, x, accept)?;
            }
        }
    }
    s.sel = Selection::caret(found.start);
    s.clamp_selection();
    Ok(())
}

fn is<T>(change: &Option<Box<PropChange<T>>>, rev: u32) -> bool {
    change.as_ref().is_some_and(|c| c.rev == rev)
}

fn settle_spot(s: &mut Session, x: &Spot, accept: bool) -> Result<(), CmdError> {
    match x.part {
        Part::Row => rows::settle_mark(s, x.story, &x.path, x.rev, accept),
        Part::Cell | Part::RowFormat | Part::Table => settle_container(s, x, accept),
        Part::LastSection => {
            if is(&s.doc.last_section.fmt_change, x.rev) {
                fmt_revisions::resolve_section(&mut s.doc.last_section, accept);
            }
            Ok(())
        }
        _ => settle_paragraph(s.doc.para_mut(x.story, &x.path)?, x, accept),
    }
}

fn settle_paragraph(p: &mut Paragraph, x: &Spot, accept: bool) -> Result<(), CmdError> {
    match x.part {
        Part::Letters(from, to) => p.format(from, to, &|c| {
            if is(&c.fmt_change, x.rev) {
                fmt_revisions::resolve_char(c, accept);
            }
        })?,
        Part::Mark if is(&p.mark.fmt_change, x.rev) => fmt_revisions::resolve_char(&mut p.mark, accept),
        Part::Paragraph if is(&p.props.fmt_change, x.rev) => {
            // A changed list number is a change of its own.
            let number = p.props.num_change.take();
            fmt_revisions::resolve_para(&mut p.props, accept);
            p.props.num_change = number;
        }
        Part::Numbering => p.props.num_change = p.props.num_change.take().filter(|c| c.rev != x.rev),
        Part::Section => {
            if let Some(section) = p.section.as_deref_mut().filter(|c| is(&c.fmt_change, x.rev)) {
                fmt_revisions::resolve_section(section, accept);
            }
        }
        _ => {}
    }
    p.touch();
    Ok(())
}

/// The formatting of one table, of one row or of one cell.
fn settle_container(s: &mut Session, x: &Spot, accept: bool) -> Result<(), CmdError> {
    let at = |i: usize| x.path.0.get(i).map_or(0, |n| *n as usize);
    let len = x.path.0.len();
    // The path of a table, then the row, then the cell.
    let depth = match x.part {
        Part::Cell => 2,
        Part::RowFormat => 1,
        _ => 0,
    };
    let Some(table) = x.path.0.get(..len.saturating_sub(depth)) else { return Ok(()) };
    let (row, cell) = (at(table.len()), at(table.len().saturating_add(1)));
    let t = s.doc.table_mut(x.story, &Path(table.to_vec()))?;
    match x.part {
        Part::Table if is(&t.props.fmt_change, x.rev) => fmt_revisions::resolve_table(t, accept),
        Part::RowFormat => {
            if let Some(row) = t.rows.get_mut(row).filter(|r| is(&r.props.fmt_change, x.rev)) {
                fmt_revisions::resolve_row(row, accept);
            }
        }
        Part::Cell => {
            if let Some(cell) = t.rows.get_mut(row).and_then(|r| r.cells.get_mut(cell)).filter(|c| is(&c.props.fmt_change, x.rev)) {
                fmt_revisions::resolve_cell(cell, accept);
            }
        }
        _ => {}
    }
    Ok(())
}
