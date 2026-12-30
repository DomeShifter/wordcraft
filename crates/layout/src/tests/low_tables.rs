//! Tables in a section that starts low on a page, under other text: that page isn't empty, so a
//! row without room there goes to the next one instead of off the end of the paper.
use crate::*;
use std::collections::BTreeMap;
use wordcraft_doc::props::HeightRule;
use wordcraft_doc::section::{SectionProps, SectionStart};
use wordcraft_doc::{Block, Paragraph, Row, Table, para_block};

const LINE: f32 = 15.0;
/// The text area's height: twelve lines.
const HEIGHT: f32 = 12.0 * LINE;

fn lines(n: usize) -> Vec<std::sync::Arc<Block>> {
    let one = || {
        let mut p = Paragraph::with_text("Text", Default::default());
        p.props.line_spacing = Some(wordcraft_doc::props::LineSpacing::Exactly(LINE));
        (p.props.space_before, p.props.space_after) = (Some(0.0), Some(0.0));
        para_block(p)
    };
    (0..n).map(|_| one()).collect()
}

/// `above` lines, a continuous section break, and in `columns` columns `before` more lines and a
/// table with rows of `rows` lines.
fn low(above: usize, columns: u32, before: usize, rows: &[usize], change: impl Fn(usize, &mut Row)) -> Document {
    crate::test_fonts();
    let mut d = Document::new();
    let s = &mut d.last_section;
    s.page_h = s.margin_top + s.margin_bottom + HEIGHT;
    d.body = lines(above);
    if above > 0 {
        let upper: SectionProps = d.last_section.clone();
        d.para_mut(StoryRef::Body, &Path::top(above - 1)).unwrap().section = Some(Box::new(upper));
        d.last_section.start = SectionStart::Continuous;
    }
    (d.last_section.columns.count, d.last_section.columns.space) = (columns, 20.0);
    d.body.extend(lines(before));
    let mut t = Table::new(rows.len(), 1, 150.0);
    for (i, (row, n)) in t.rows.iter_mut().zip(rows).enumerate() {
        row.cells[0].blocks = lines(*n);
        change(i, row);
    }
    d.body.push(std::sync::Arc::new(Block::Table(t)));
    d.body.extend(lines(1));
    d
}

/// A line of the table: page, column (its left edge) and top.
type Place = (usize, i32, f32);

/// The table's rows as laid out: per row the places of its lines, several for a repeated one.
/// Nothing may end below the text area, but in the rows `over`.
fn rows(what: &str, d: &Document, over: &[u32]) -> BTreeMap<u32, Vec<Place>> {
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    let end = d.last_section.margin_top + HEIGHT;
    let mut rows = BTreeMap::<u32, Vec<Place>>::new();
    let mut shown = BTreeMap::new();
    for (page, it) in l.pages.iter().enumerate().flat_map(|(n, p)| p.items.iter().map(move |i| (n, i))) {
        let (path, bottom) = match it {
            Placed::Lines { path, para, l0, l1, x, y, .. } => {
                *shown.entry(path.0.clone()).or_insert(0) += l1 - l0;
                if let [_, row, ..] = path.0[..] {
                    rows.entry(row).or_default().push((page, *x as i32, *y));
                }
                (path.0.clone(), item_bottom(*y, para, *l0, *l1).unwrap_or(0.0))
            }
            Placed::Cell { table, row, rect, .. } => ([&table.0[..], &[*row as u32]].concat(), rect.bottom()),
            _ => continue,
        };
        // (A row's border may stand a little below its text.)
        let may = path.get(1).is_some_and(|r| over.contains(r));
        assert!(may || bottom <= end + 1.0, "{what}: {path:?} ends at {bottom} on page {page}, below {end}");
    }
    for path in d.para_paths(StoryRef::Body) {
        assert!(shown.contains_key(&path.0), "{what}: {:?} is on no page", path.0);
    }
    for (row, at) in &rows {
        assert!(at.is_sorted_by(|a, b| a.0 <= b.0), "{what}: row {row} is out of order: {at:?}");
    }
    rows
}

fn kinds() -> [(&'static str, bool, fn(usize, &mut Row)); 4] {
    [
        ("breakable", false, |_, _| {}),
        ("can't split", true, |_, r| r.props.cant_split = true),
        ("exact", true, |_, r| (r.props.height, r.props.height_rule) = (Some(5.0 * LINE), HeightRule::Exact)),
        ("at least", false, |_, r| (r.props.height, r.props.height_rule) = (Some(5.0 * LINE), HeightRule::AtLeast)),
    ]
}

/// Whatever is above: a breakable row goes on on the next page, the others move there whole.
#[test]
fn a_row_that_starts_low_on_a_page_stays_on_the_paper() {
    for (kind, whole, change) in kinds() {
        for columns in [1, 2] {
            for above in 0..12 {
                for before in 0..4 {
                    let what = format!("{kind}, {columns} columns, {above} lines above and {before} in the section");
                    let rows = rows(&what, &low(above, columns, before, &[4, 5, 2], change), &[]);
                    for (row, at) in rows {
                        assert_eq!(at.len(), [4, 5, 2][row as usize], "{what}: row {row} is there once");
                        let together = at.iter().all(|p| (p.0, p.1) == (at[0].0, at[0].1));
                        assert!(together || !whole, "{what}: row {row} is split: {at:?}");
                    }
                }
            }
        }
    }
}

/// The first page is used as far as it goes, and a row that moves on takes the next page, not the
/// next column, which is as low.
#[test]
fn a_row_without_room_in_low_columns_starts_the_next_page() {
    for columns in [1, 2] {
        for (kind, whole, change) in kinds() {
            // Three lines of room: a breakable row starts there.
            let rows = rows(kind, &low(9, columns, 0, &[5], change), &[]);
            let first = rows[&0][0];
            assert_eq!(first.0, usize::from(whole || kind == "at least"), "{kind}, {columns} columns: {first:?}");
            assert!(first.1 <= SectionProps::default().margin_left as i32 + 20, "{kind}: in the first column");
        }
    }
}

/// Repeated header rows never stand alone in a low column, and rows kept with the next one go along.
#[test]
fn header_and_kept_rows_go_along() {
    for columns in [1, 2, 3] {
        for above in 0..12 {
            for before in 0..3 {
                let what = format!("{columns} columns, {above} lines above and {before} in the section");
                let d = low(above, columns, before, &[1, 3, 8, 5], |i, r| (r.props.header, r.props.cant_split) = (i == 0, true));
                let got = rows(&what, &d, &[]);
                for h in &got[&0] {
                    let under = (1..4).any(|r| got[&r].iter().any(|p| (p.0, p.1) == (h.0, h.1)));
                    assert!(under, "{what}: a header row alone at {h:?}: {got:?}");
                }
                let d = low(above, columns, before, &[1, 1, 5], |i, r| {
                    r.props.cant_split = true;
                    for b in &mut r.cells[0].blocks {
                        if let Block::Para(p) = std::sync::Arc::make_mut(b) {
                            p.props.keep_next = Some(i < 2);
                        }
                    }
                });
                let got = rows(&what, &d, &[]);
                assert_eq!(got[&0][0].0, got[&2][0].0, "{what}: kept rows are apart: {got:?}");
            }
        }
    }
}

/// On a page with nothing else a row is placed, whatever its height, and the layout ends.
#[test]
fn a_row_higher_than_a_page_is_still_placed_on_an_empty_one() {
    for columns in [1, 2] {
        for above in [0, 3, 11] {
            let d = low(above, columns, 0, &[20, 1], |_, r| r.props.cant_split = true);
            let rows = rows("higher than a page", &d, &[0]);
            assert_eq!((rows[&0].len(), rows[&0][0].0), (20, usize::from(above > 0)), "{above} lines above, {columns} columns");
        }
    }
}
