//! Columns of different widths: a paragraph running from one into the next is broken for the
//! width of each column it goes through.
use super::rect_shape;
use crate::*;
use wordcraft_doc::para::{Anchor, COLUMN_BREAK, Float, OBJ, PAGE_BREAK, Wrap};
use wordcraft_doc::props::{LineSpacing, Rgb};
use wordcraft_doc::section::{SectionProps, SectionStart};
use wordcraft_doc::{Block, Pos, Table, para_block};

const GAP: f32 = 20.0;
const NARROW: f32 = 110.0;
const WIDE: f32 = 260.0;

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

/// `n` words of different lengths.
fn words(n: usize) -> String {
    let list = ["a", "column", "of", "text", "running", "into", "the", "next", "one", "wide", "or", "narrow"];
    (0..n).map(|i| list[(i * 7 + i / 5) % list.len()]).collect::<Vec<_>>().join(" ")
}

/// A section with columns `widths` wide, `height` of text on a page.
fn section(widths: &[f32], height: f32) -> SectionProps {
    let mut s = SectionProps::default();
    s.page_w = s.margin_left + s.margin_right + widths.iter().sum::<f32>() + GAP * (widths.len() - 1) as f32;
    s.page_h = s.margin_top + s.margin_bottom + height;
    s.columns.count = widths.len() as u32;
    s.columns.space = GAP;
    s.columns.widths = widths.iter().map(|w| (*w, GAP)).collect();
    s
}

fn doc(p: Paragraph, widths: &[f32], height: f32) -> Document {
    crate::test_fonts();
    let mut d = Document::new();
    d.last_section = section(widths, height);
    d.body = vec![para_block(p)];
    d
}

fn para(text: &str) -> Paragraph {
    let mut p = Paragraph::with_text(text, Default::default());
    p.props.space_after = Some(0.0);
    p
}

/// The lines of a paragraph in one column.
struct Piece {
    page: usize,
    col: usize,
    x: f32,
    lines: Vec<para::Line>,
}

/// The pieces of the body's paragraphs, in order, for columns `widths` wide.
fn pieces(l: &DocLayout, widths: &[f32]) -> Vec<Piece> {
    let left = SectionProps::default().margin_left;
    let mut out = Vec::new();
    for (page, pg) in l.pages.iter().enumerate() {
        for it in &pg.items {
            let Placed::Lines { story: StoryRef::Body, para, l0, l1, x, .. } = it else { continue };
            let mut at = left;
            let col = widths
                .iter()
                .position(|w| {
                    let here = (*x - at).abs() < 0.5;
                    at += w + GAP;
                    here
                })
                .expect("in a column");
            out.push(Piece { page, col, x: *x, lines: para.lines[*l0..*l1].to_vec() });
        }
    }
    out
}

/// Each piece's lines are those the rest of the text gets in one column of that width, and
/// together they are the whole text.
fn assert_broken_for_their_columns(what: &str, p: &Paragraph, widths: &[f32], height: f32) -> Vec<Piece> {
    let got = pieces(&lay(&doc(p.clone(), widths, height)), widths);
    let mut at = 0;
    for (k, piece) in got.iter().enumerate() {
        let start = piece.lines[0].start;
        assert_eq!(start, at, "{what}: piece {k} goes on where the last one ended");
        let mut rest = para(&p.text[start..]);
        rest.props = p.props.clone();
        if start > 0 {
            rest.props.indent_first = Some(0.0);
        }
        let alone = pieces(&lay(&doc(rest, &[widths[piece.col]], 5000.0)), &[widths[piece.col]]);
        let want: Vec<(usize, usize)> = alone.iter().flat_map(|a| &a.lines).map(|l| (l.start + start, l.stop + start)).collect();
        let have: Vec<(usize, usize)> = piece.lines.iter().map(|l| (l.start, l.stop)).collect();
        assert_eq!(have, want[..have.len()], "{what}: piece {k}, in column {} on page {}", piece.col, piece.page);
        // And each letter stands where it does there.
        for (l, a) in piece.lines.iter().zip(alone.iter().flat_map(|a| &a.lines)) {
            let same = l.xs.len() == a.xs.len() && l.xs.iter().zip(&a.xs).all(|(x, y)| (x - y).abs() < 0.05);
            assert!(same, "{what}: piece {k}: {:?}, not {:?}", l.xs, a.xs);
        }
        at = piece.lines.last().unwrap().stop;
    }
    assert_eq!(at, p.text.len(), "{what}: all of the text is shown");
    got
}

#[test]
fn a_paragraph_running_on_takes_each_column_s_width() {
    for (what, widths) in [
        ("narrow to wide", vec![NARROW, WIDE]),
        ("wide to narrow", vec![WIDE, NARROW]),
        ("three columns", vec![150.0, 90.0, 220.0]),
        ("the last two alike", vec![90.0, 200.0, 200.0]),
    ] {
        // Enough for three pages: the last column's text goes on in the first of the next page.
        let got = assert_broken_for_their_columns(what, &para(&words(420)), &widths, 150.0);
        assert!(got.last().unwrap().page >= 2, "{what}: over three pages");
        assert!(got.iter().any(|p| p.col == widths.len() - 1), "{what}: every column is used");
    }
}

#[test]
fn a_break_inside_the_paragraph_takes_the_new_column_s_width() {
    for brk in [COLUMN_BREAK, PAGE_BREAK] {
        // Narrow, wide and narrow again: each stretch overflows none of its columns.
        for widths in [[NARROW, WIDE, 80.0], [WIDE, NARROW, WIDE]] {
            let text = format!("{}{brk}{}{brk}{}", words(12), words(11), words(13));
            assert_broken_for_their_columns(&format!("{brk:?} {widths:?}"), &para(&text), &widths, 300.0);
        }
        // A break, then the text runs on by itself.
        let text = format!("{}{brk}{}", words(12), words(200));
        assert_broken_for_their_columns(&format!("{brk:?}, then running on"), &para(&text), &[NARROW, WIDE], 150.0);
    }
}

#[test]
fn indents_and_tab_stops_keep_their_place_in_the_new_column() {
    let mut p = para(&words(90).replace("the next", "the\tnext").replace("into", "\tinto"));
    (p.props.indent_left, p.props.indent_right, p.props.indent_first) = (Some(14.0), Some(9.0), Some(10.0));
    p.props.tabs = Some(vec![wordcraft_doc::props::TabStop { pos: 60.0, align: Default::default(), leader: Default::default() }]);
    for widths in [[NARROW, WIDE], [WIDE, NARROW]] {
        let got = assert_broken_for_their_columns("tabs", &p, &widths, 150.0);
        for piece in &got {
            for l in &piece.lines {
                assert!((l.right - (widths[piece.col] - 9.0)).abs() < 0.01, "column {}: to its own right indent: {}", piece.col, l.right);
            }
        }
    }
}

/// Lines a column takes and leaves over, by its own lines: never one line alone at the end of a
/// column or at the start of the next (where the paragraph is long enough to avoid it).
#[test]
fn widow_and_orphan_control_counts_the_lines_as_they_are_in_the_next_column() {
    let mut last_alone = 0;
    for widths in [[NARROW, WIDE], [WIDE, NARROW], [70.0, 300.0]] {
        for n in 20..130 {
            let what = format!("{widths:?}, {n} words");
            let mut p = para(&words(n));
            let got = assert_broken_for_their_columns(&what, &p, &widths, 150.0);
            if got.len() > 1 {
                assert!(got[0].lines.len() >= 2, "{what}: a first line alone");
                assert!(got.last().unwrap().lines.len() >= 2, "{what}: a last line alone");
            }
            // Without it columns are filled, and the last line may stand alone.
            p.props.widow_control = Some(false);
            let free = assert_broken_for_their_columns(&what, &p, &widths, 150.0);
            last_alone += usize::from(free.len() > 1 && free.last().unwrap().lines.len() == 1);
            // Up to the first piece it shortens.
            for (a, b) in got.iter().zip(&free).take_while(|(a, b)| a.lines[0].start == b.lines[0].start) {
                assert!(a.lines.len() <= b.lines.len(), "{what}: control only takes lines along");
            }
        }
    }
    assert!(last_alone > 5, "the lengths tried include last lines that would stand alone: {last_alone}");
}

#[test]
fn justified_lines_end_at_their_own_column_s_edge() {
    let mut p = para(&words(150));
    p.props.align = Some(wordcraft_doc::props::Align::Justify);
    for widths in [[NARROW, WIDE], [WIDE, NARROW]] {
        let got = assert_broken_for_their_columns("justified", &p, &widths, 150.0);
        for l in got.iter().flat_map(|piece| piece.lines.iter().map(|l| (piece.col, l))).filter(|(_, l)| l.end == para::LineEnd::Wrap) {
            let (col, l) = l;
            // The space the line was broken at hangs past the edge.
            let ink = l.xs[l.xs.len() - 2];
            assert!((ink - widths[col]).abs() < 0.6, "column {col}: the line ends at {ink}, not {}", widths[col]);
        }
    }
}

#[test]
fn right_to_left_text_starts_at_its_own_column_s_right_edge() {
    // `xs` are the letters' left sides: the first one's right side is a letter further.
    let letter = 12.0;
    for text in [words(150), "עמודה של טקסט הממשיכה אל הבאה ".repeat(25).trim_end().to_string()] {
        let mut p = para(&text);
        p.props.bidi = Some(true);
        p.props.indent_left = Some(12.0);
        for widths in [[NARROW, WIDE], [WIDE, NARROW]] {
            let got = assert_broken_for_their_columns("right to left", &p, &widths, 150.0);
            assert!(got.len() > 1);
            for piece in &got {
                for l in &piece.lines {
                    let (left, right) = (l.xs.iter().copied().fold(f32::MAX, f32::min), l.xs.iter().copied().fold(f32::MIN, f32::max));
                    let edge = widths[piece.col] - 12.0;
                    assert!(right < edge + 0.6 && right > edge - letter, "column {}: starts at {right}", piece.col);
                    assert!(left > -6.0, "column {}: stays inside: {left}", piece.col);
                }
            }
        }
    }
}

/// A picture beside the text in the second column: the lines there go around it, those below it
/// have the column's whole width.
#[test]
fn text_goes_around_a_picture_in_a_column_of_another_width() {
    for (widths, bidi) in [([NARROW, WIDE], false), ([WIDE, 180.0], false), ([NARROW, WIDE], true)] {
        let mut p = para(&words(170));
        p.props.bidi = Some(bidi);
        let mut d = doc(p, &widths, 150.0);
        let left = d.last_section.margin_left + widths[0] + GAP;
        let top = d.last_section.margin_top;
        let f = Float { wrap: Wrap::Square, h_rel: Anchor::Page, v_rel: Anchor::Page, x: left, y: top, ..Default::default() };
        d.insert_object(&Pos::body(0, 0), rect_shape(80.0, 60.0, f), &Default::default()).unwrap();
        let l = lay(&d);
        let got = pieces(&l, &widths);
        let second = got.iter().find(|p| p.page == 0 && p.col == 1).unwrap();
        let first_top = second.lines[0].top;
        let (mut beside, mut below) = (0, 0);
        for l in &second.lines {
            assert!((l.right - widths[1]).abs() < 0.01 || bidi, "to the column's edge: {}", l.right);
            if l.top - first_top < 59.0 {
                beside += 1;
                assert!(l.xs.iter().all(|x| *x >= 79.5), "{widths:?} {bidi}: under the picture: {:?}", l.xs);
            } else {
                below += 1;
                assert!(l.left.min(l.right) < 1.0, "{widths:?} {bidi}: below it from the column's edge: {}", l.left);
            }
        }
        assert!(beside >= 3 && below >= 3, "{beside} beside, {below} below");
        let shown: usize = got.iter().flat_map(|p| &p.lines).map(|l| l.stop - l.start).sum();
        assert_eq!(shown, d.para(StoryRef::Body, &Path::top(0)).unwrap().len(), "all of the text");
    }
}

/// An inline picture in the text goes over with its line, and the lines after it still fit.
#[test]
fn an_inline_picture_goes_along() {
    for widths in [[NARROW, WIDE], [WIDE, NARROW]] {
        let mut d = doc(para(&words(170)), &widths, 150.0);
        for at in [60, 260, 420] {
            let f = Float { wrap: Wrap::Inline, ..Default::default() };
            d.insert_object(&Pos::body(0, at), rect_shape(50.0, 30.0, f), &Default::default()).unwrap();
        }
        let got = pieces(&lay(&d), &widths);
        let mut at = 0;
        for piece in &got {
            for l in &piece.lines {
                assert_eq!(l.start, at);
                at = l.stop;
                assert!((l.right - widths[piece.col]).abs() < 0.01, "column {}: {}", piece.col, l.right);
                assert!(l.xs[l.xs.len() - 2] <= widths[piece.col] + 0.5, "column {}: past its edge", piece.col);
            }
        }
        assert_eq!(at, d.para(StoryRef::Body, &Path::top(0)).unwrap().len());
    }
}

#[test]
fn the_caret_and_a_click_agree_after_the_change_of_width() {
    for widths in [[NARROW, WIDE], [WIDE, NARROW]] {
        for bidi in [false, true] {
            let mut p = para(&words(150));
            p.props.bidi = Some(bidi);
            let len = p.text.len();
            let l = lay(&doc(p, &widths, 150.0));
            let got = pieces(&l, &widths);
            for off in 0..=len {
                let c = l.caret(&Pos::body(0, off)).unwrap();
                let piece = got.iter().rev().find(|p| p.lines[0].start <= off).unwrap();
                assert_eq!(c.page, piece.page, "offset {off}");
                assert!(c.x >= piece.x - 6.0 && c.x <= piece.x + widths[piece.col] + 6.0, "offset {off}: the caret is in column {}", piece.col);
                let hit = l.hit(c.page, c.x, c.top + c.height / 2.0, StoryRef::Body).unwrap();
                assert_eq!(hit.off, off, "{widths:?}, right to left {bidi}: a click on the caret");
            }
        }
    }
}

#[test]
fn borders_and_shading_are_as_wide_as_each_column() {
    let mut p = para(&words(150));
    p.props.shading = Some(Rgb(200, 220, 240));
    let widths = [NARROW, WIDE];
    let l = lay(&doc(p, &widths, 150.0));
    let fills: Vec<f32> = l.pages[0].items.iter().filter_map(|i| if let Placed::Fill { rect, .. } = i { Some(rect.w) } else { None }).collect();
    assert_eq!(fills.len(), 2, "{fills:?}");
    for (have, want) in fills.iter().zip(widths) {
        assert!((have - want).abs() < 0.5, "{fills:?}");
    }
}

/// The last page of a section of columns followed by more text on that page: its columns end level.
#[test]
fn balanced_columns_of_different_widths_end_level() {
    for widths in [[NARROW, WIDE], [WIDE, NARROW]] {
        let mut p = para(&words(150));
        let mut s = section(&widths, 600.0);
        let page = (s.page_w, s.page_h);
        s.start = SectionStart::Continuous;
        p.section = Some(Box::new(s));
        let mut d = doc(p, &widths, 600.0);
        d.last_section.columns = Default::default();
        (d.last_section.page_w, d.last_section.page_h) = page;
        d.last_section.start = SectionStart::Continuous;
        d.body.push(para_block(para("After the columns")));
        let l = lay(&d);
        let height = |x0: f32| {
            l.pages[0]
                .items
                .iter()
                .filter_map(|i| match i {
                    Placed::Lines { path, para, l0, l1, x, y, .. } if *path == Path::top(0) && (x - x0).abs() < 0.5 => {
                        item_bottom(*y, para, *l0, *l1)
                    }
                    _ => None,
                })
                .reduce(f32::max)
                .unwrap_or(0.0)
        };
        let left = d.last_section.margin_left;
        let (a, b) = (height(left), height(left + widths[0] + GAP));
        // One line of the wide column is more than two of the narrow one.
        assert!(b > 0.0 && (a - b).abs() < 50.0, "{widths:?}: the columns end at {a} and {b}");
    }
}

/// Columns of one width are laid out as before: every paragraph once, its lines shared by all of
/// its columns.
#[test]
fn equal_columns_lay_each_paragraph_out_once() {
    crate::test_fonts();
    for widths in [vec![], vec![(180.0, GAP), (180.0, GAP)]] {
        let mut d = Document::new();
        d.last_section = section(&[180.0, 180.0], 150.0);
        d.last_section.columns.widths = widths;
        d.body = (0..6).map(|i| para_block(para(&words(120 + i)))).collect();
        let mut c = LayoutCache::new();
        let l = layout(&d, &mut c, &LayoutOptions::default());
        assert!(l.pages.len() > 2);
        assert_eq!(c.misses, 6, "each paragraph is laid out once");
    }
}

/// What takes its whole line (a horizontal rule, a numbered equation) takes that of the column it
/// is in, not that of the column the paragraph started in.
#[test]
fn a_rule_and_a_numbered_equation_are_as_wide_as_their_own_column() {
    use wordcraft_doc::math::{Math, parse_linear};
    let mut rule = rect_shape(0.0, 1.5, Default::default());
    if let InlineObject::Shape { extra, .. } = &mut rule {
        extra.hr = Some(wordcraft_doc::connector::HorizontalRule { pct: 100.0, align: Default::default(), standard: true });
    }
    let math = Math { nodes: parse_linear("a=b#"), ..Default::default() };
    let equation = InlineObject::Equation { linear: "a=b#".into(), display: true, math };
    for (what, object) in [("rule", rule), ("equation", equation)] {
        for widths in [[NARROW, WIDE], [WIDE, NARROW]] {
            let mut d = doc(para(&words(170)), &widths, 150.0);
            let got = pieces(&lay(&d), &widths);
            // One in each column of the first page; the later one first, so the other's place holds.
            let at = [got[0].lines[2].start, got[1].lines[2].start];
            for n in [at[1], at[0]] {
                d.insert_object(&Pos::body(0, n), object.clone(), &Default::default()).unwrap();
            }
            let mut seen = Vec::new();
            for it in &lay(&d).pages[0].items {
                let Placed::Lines { story: StoryRef::Body, para, l0, l1, x, .. } = it else { continue };
                let col = usize::from(*x > d.last_section.margin_left + 1.0);
                for l in &para.lines[*l0..*l1] {
                    for (c, xs) in (l.c0..l.c1).zip(l.xs.windows(2)) {
                        if matches!(para.clusters[c].kind, para::ClKind::Object(_)) {
                            seen.push((col, xs[1] - xs[0]));
                        }
                    }
                }
            }
            assert_eq!(seen.iter().map(|s| s.0).collect::<Vec<_>>(), [0, 1], "{what}, {widths:?}: one in each column");
            for (col, w) in seen {
                assert!((w - widths[col]).abs() < 0.5, "{what}, {widths:?}: {w} wide in column {col}");
            }
        }
    }
}

/// A block of a section whose columns are levelled: words, with those of a footnote at their end.
#[derive(Clone, Debug)]
enum Part {
    Text(usize, usize),
    /// Rows of cells, each as a text.
    Table(Vec<Vec<(usize, usize)>>),
}

/// A section of `parts`, the last one a text; below it, in columns as well, `after` and "After.".
fn levelled(widths: &[f32], height: f32, parts: &[Part], after: &[Part]) -> Document {
    use wordcraft_doc::PartKind;
    use wordcraft_doc::para::NoteKind;
    let words = |n: usize| vec!["word"; n].join(" ");
    // With the space after a paragraph as it is by default.
    let text = |n: usize| Paragraph::with_text(&words(n), Default::default());
    let mut d = doc(text(0), widths, height);
    d.body.clear();
    let mut texts = Vec::new();
    for (i, part) in parts.iter().chain(after).enumerate() {
        d.body.push(match part {
            Part::Text(n, note) => {
                texts.push((Path::top(i), *n, *note));
                para_block(text(*n))
            }
            Part::Table(rows) => {
                let mut t = Table::new(rows.len(), rows[0].len(), widths[0]);
                for (r, row) in rows.iter().enumerate() {
                    for (c, (n, note)) in row.iter().enumerate() {
                        t.rows[r].cells[c].blocks = vec![para_block(text(*n))];
                        texts.push((Path(vec![i as u32, r as u32, c as u32, 0]), *n, *note));
                    }
                }
                std::sync::Arc::new(Block::Table(t))
            }
        });
    }
    let end = Some(Box::new(d.last_section.clone()));
    d.para_mut(StoryRef::Body, &Path::top(parts.len() - 1)).unwrap().section = end;
    d.last_section.start = SectionStart::Continuous;
    d.body.push(para_block(Paragraph::with_text("After.", Default::default())));
    for (path, n, note) in texts.into_iter().filter(|t| t.2 > 0) {
        let id = d.add_part(PartKind::Footnote, vec![para_block(text(note))]);
        let note = InlineObject::NoteRef { kind: NoteKind::Footnote, id, custom: String::new() };
        d.insert_object(&Pos { story: StoryRef::Body, path, off: words(n).len() }, note, &Default::default()).unwrap();
    }
    d
}

/// Text that is on no page, and what ends below the paper's edge: text, a cell or a footnote.
fn lost(d: &Document) -> (Vec<String>, Vec<String>) {
    let l = lay(d);
    let (mut missing, mut below) = (Vec::new(), Vec::new());
    let mut shown = std::collections::HashMap::new();
    for (page, it) in l.pages.iter().enumerate().flat_map(|(n, p)| p.items.iter().map(move |i| (n, i))) {
        let Placed::Lines { story, path, para, l0, l1, y, .. } = it else { continue };
        if *story == StoryRef::Body {
            *shown.entry(path.0.clone()).or_insert(0) += para.lines[*l0..*l1].iter().map(|l| l.stop - l.start).sum::<usize>();
        }
        // One line higher than the page has nowhere to go.
        let end = item_bottom(*y, para, *l0, *l1).unwrap_or(0.0);
        if l1 - l0 > 1 && end > d.last_section.page_h + 1.0 {
            below.push(format!("{story:?} {:?} ends at {end:.0} on page {page}, {} high", path.0, d.last_section.page_h));
        }
    }
    for path in d.para_paths(StoryRef::Body) {
        let (have, all) = (shown.get(&path.0), d.para(StoryRef::Body, &path).unwrap().len());
        if have != Some(&all) {
            missing.push(format!("{:?}: {have:?} of {all} bytes on a page", path.0));
        }
    }
    (missing, below)
}

/// A levelling pass stops at the first paragraph that spills onto another page; when no height
/// fitted, as a note took the room, the paragraphs after it were on no page at all.
#[test]
fn levelling_columns_never_leaves_a_paragraph_out() {
    use Part::Text;
    let cases = [
        ([170.0, 170.0], 100.0, [Text(15, 0), Text(6, 27)]),
        ([170.0, 170.0], 100.0, [Text(30, 0), Text(3, 27)]),
        ([170.0, 170.0], 100.0, [Text(16, 0), Text(16, 30)]),
        ([180.0, 80.0], 100.0, [Text(10, 0), Text(3, 26)]),
        ([120.0, 100.0], 100.0, [Text(12, 24), Text(5, 0)]),
        ([100.0, 80.0], 150.0, [Text(8, 16), Text(6, 13)]),
    ];
    for (widths, height, parts) in cases {
        let lost = lost(&levelled(&widths, height, &parts, &[]));
        assert_eq!(lost, Default::default(), "{widths:?} {height} {parts:?}");
    }
}

/// Text that has no room beside a note goes to the next page. Left here in uneven columns down to
/// the bottom, it made the table that follows run off the end of the paper.
#[test]
fn a_table_below_levelled_columns_stays_on_the_paper() {
    use Part::{Table, Text};
    let cases = [
        ([170.0; 3], 90.0, vec![Text(25, 0), Text(0, 1)], 30),
        ([170.0; 3], 210.0, vec![Text(90, 1), Text(103, 0), Text(96, 20)], 30),
        ([160.0, 200.0, 120.0], 270.0, vec![Text(61, 0), Text(91, 1), Text(21, 0)], 90),
    ];
    for (widths, height, parts, words) in cases {
        let lost = lost(&levelled(&widths, height, &parts, &[Table(vec![vec![(words, 0)]])]));
        assert_eq!(lost, Default::default(), "{widths:?} {height} {parts:?} {words}");
    }
}

/// What `made_up` gives: widths, height, the levelled section and what follows it.
type MadeUp = (Vec<f32>, f32, Vec<Part>, Vec<Part>);

/// A section by the number `seed`: a few texts and tables on low pages, footnotes under both, and
/// often a table below it.
fn made_up(seed: u64) -> MadeUp {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut to = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        ((state >> 20) % n as u64) as usize
    };
    let count = 2 + to(2);
    let widths = if to(2) == 0 { vec![170.0; count] } else { (0..count).map(|_| 60.0 + 10.0 * to(20) as f32).collect() };
    let height = 90.0 + 30.0 * to(8) as f32;
    let mut part = |table: bool| {
        let (rows, cells) = (1 + to(3), 1 + to(2));
        let mut text = |most: usize| (to(most), if to(4) == 0 { 1 + to(30) } else { 0 });
        if table {
            return Part::Table((0..rows).map(|_| (0..cells).map(|_| text(40)).collect()).collect());
        }
        let (n, note) = text(120);
        Part::Text(n, note)
    };
    let mut parts: Vec<_> = (0..1 + seed % 3).map(|i| part((seed / 3 + i) % 3 == 0)).collect();
    parts.push(part(false));
    let after = if seed % 4 == 0 { Vec::new() } else { vec![part(true)] };
    (widths, height, parts, after)
}

/// The same for made-up documents. A row that starts low on a page can run off it without any
/// levelling, so only those are held to the paper where the levelling alone decides.
#[test]
fn levelling_made_up_columns_loses_nothing() {
    let on_paper = [95, 275, 281, 299, 306, 310, 313, 331, 378, 393, 401, 414, 432, 477, 479, 529, 562];
    for seed in 0..600 {
        let (widths, height, parts, after) = made_up(seed);
        let (missing, below) = lost(&levelled(&widths, height, &parts, &after));
        let ok = missing.is_empty() && (below.is_empty() || !on_paper.contains(&seed));
        assert!(ok, "{seed}: {widths:?} {height} {parts:?} {after:?}: {missing:?} {below:?}");
    }
}

/// A row of text both sides of a picture stays together. When a footnote pushes the right half of
/// the only row left in a column on, the left half goes along, and is broken for its new column
/// too, though the text after it was broken for that column already.
#[test]
fn a_row_moving_on_whole_is_broken_for_its_new_column() {
    use wordcraft_doc::PartKind;
    use wordcraft_doc::para::NoteKind;
    let widths = [NARROW, WIDE, 90.0];
    for at in 1..120 {
        let mut p = para(&words(60));
        p.props.widow_control = Some(false);
        let mut d = doc(p, &widths, 60.0);
        // A section above leaves room for one row on the first page.
        let mut above = para("Above.");
        above.props.line_spacing = Some(LineSpacing::Exactly(35.0));
        above.section = Some(Box::new(d.last_section.clone()));
        d.last_section.start = SectionStart::Continuous;
        d.body.insert(0, para_block(above));
        // In the middle of the second column, as high as the page.
        let (x, y) = (d.last_section.margin_left + NARROW + GAP + 100.0, d.last_section.margin_top);
        let f = Float { wrap: Wrap::Square, h_rel: Anchor::Page, v_rel: Anchor::Page, x, y, ..Default::default() };
        d.insert_object(&Pos::body(1, 0), rect_shape(60.0, 58.0, f), &Default::default()).unwrap();
        let id = d.add_part(PartKind::Footnote, vec![para_block(para("Note."))]);
        let note = InlineObject::NoteRef { kind: NoteKind::Footnote, id, custom: String::new() };
        let at = OBJ.len_utf8() + at;
        d.insert_object(&Pos::body(1, at), note, &Default::default()).unwrap();
        let pieces = pieces(&lay(&d), &widths);
        // The note is in the right half: the left half fits in the third column, once it
        // is broken for it.
        if (43..53).contains(&at) {
            let first: Vec<usize> = pieces.iter().filter(|p| p.page == 0).map(|p| p.col).collect();
            assert_eq!(first, [0, 0, 2], "note at {at}: the columns with text on the first page");
        }
        for piece in &pieces {
            for l in &piece.lines {
                let width = widths[piece.col];
                let what = format!("note at {at}: line {}..{} in column {} on page {}", l.start, l.stop, piece.col, piece.page);
                assert!(l.right <= width + 0.01, "{what}: broken for {}", l.right);
                if piece.col != 1 {
                    assert!((l.right - width).abs() < 0.01, "{what}: broken for {}", l.right);
                }
            }
        }
    }
}

/// The empty line after a column break at the paragraph's end is where an empty paragraph of that
/// column has it: the caret stands at that column's middle or right edge.
#[test]
fn an_empty_last_line_is_as_wide_as_its_own_column() {
    use wordcraft_doc::props::Align;
    for widths in [[NARROW, WIDE], [WIDE, NARROW]] {
        for (align, bidi) in [(Align::Center, false), (Align::Right, false), (Align::Left, true), (Align::Center, true)] {
            // One line before the break, and several.
            for n in [2, 40] {
                let mut p = para(&format!("{}{COLUMN_BREAK}", words(n)));
                (p.props.align, p.props.bidi) = (Some(align), Some(bidi));
                let mut empty = para("");
                empty.props = p.props.clone();
                let last = |p: Paragraph, widths: &[f32]| {
                    let piece = pieces(&lay(&doc(p, widths, 300.0)), widths).pop().unwrap();
                    let l = piece.lines.last().unwrap().clone();
                    (piece.col, l.start == l.stop, l.xs[0], l.left, l.right)
                };
                let (col, is_empty, x, left, right) = last(p, &widths);
                assert_eq!((col, is_empty), (1, true));
                let (.., want_x, want_left, want_right) = last(empty, &widths[1..]);
                let off = (x - want_x).abs().max((left - want_left).abs()).max((right - want_right).abs());
                assert!(off < 0.01, "{widths:?} {align:?} {bidi} {n}: at {x} in {left}..{right}, not {want_x} in {want_left}..{want_right}");
            }
        }
    }
}

/// A right-to-left list paragraph opening with a page break has its number on the next page, at
/// the right edge of the column there.
#[test]
fn a_right_to_left_number_after_a_page_break_is_at_its_own_column_s_edge() {
    for widths in [[NARROW, WIDE], [WIDE, NARROW]] {
        let item = |text: String, widths: &[f32], before: &str| {
            let mut d = doc(para(before), widths, 150.0);
            d.body.push(para_block(para(&text)));
            let id = std::sync::Arc::make_mut(&mut d.numbering).add_list(wordcraft_doc::ListKind::Numbered);
            let p = d.para_mut(StoryRef::Body, &Path::top(1)).unwrap();
            p.props.numbering = Some(wordcraft_doc::props::NumRef { num: id, level: 0 });
            p.props.bidi = Some(true);
            let l = lay(&d);
            let placed = l.pages.iter().enumerate().flat_map(|(n, pg)| pg.items.iter().map(move |i| (n, i)));
            let found: Vec<(usize, f32)> = placed
                .filter_map(|(n, i)| match i {
                    Placed::Lines { path, para, l0, l1, .. } if *path == Path::top(1) && (*l0..*l1).contains(&para.label_line()) => {
                        Some((n, para.label.as_ref().unwrap().x))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(found.len(), 1);
            found[0]
        };
        // It starts in the second column; its text is in the first of the next page.
        let (page, x) = item(format!("{PAGE_BREAK}{}", words(6)), &widths, &format!("{}{COLUMN_BREAK}", words(3)));
        let (_, want) = item(words(6), &widths[..1], "Before");
        assert_eq!(page, 1);
        assert!((x - want).abs() < 0.01, "{widths:?}: the number is at {x}, not {want}");
    }
}

fn layouts_of<'a>(l: &'a DocLayout, block: usize) -> Vec<&'a std::sync::Arc<ParaLayout>> {
    let items = l.pages.iter().flat_map(|p| p.items.iter());
    items.filter_map(|i| if let Placed::Lines { path, para, .. } = i { (*path == Path::top(block)).then_some(para) } else { None }).collect()
}

/// A long paragraph's text is shaped once however many columns it runs through: only its later
/// lines are broken again, and those layouts share the text.
#[test]
fn a_long_paragraph_is_shaped_once_for_all_its_columns() {
    let mut c = LayoutCache::new();
    let l = layout(&doc(para(&words(900)), &[NARROW, WIDE], 150.0), &mut c, &LayoutOptions::default());
    assert!(l.pages.len() > 4 && c.len() > 8, "{} pages, {} layouts", l.pages.len(), c.len());
    let texts: std::collections::HashSet<_> = c.paras.values().map(|pl| std::sync::Arc::as_ptr(&pl.clusters)).collect();
    assert_eq!(texts.len(), 1, "of {} layouts", c.len());
    // Each layout has a number of its own, the ones made from another too.
    let numbers: std::collections::HashSet<_> = c.paras.values().map(|pl| &pl.number).collect();
    assert_eq!(numbers.len(), c.len());
}

/// Old layouts are dropped by their size, not only by their number; those of the text shown stay.
#[test]
fn layouts_no_longer_shown_are_dropped_before_they_fill_the_memory() {
    let widths = [NARROW, WIDE];
    let mut d = doc(para(&words(900)), &widths, 150.0);
    d.body.push(para_block(para(&words(50))));
    let len = d.para(StoryRef::Body, &Path::top(0)).unwrap().len();
    let mut c = LayoutCache::new();
    let mut type_one = |c: &mut LayoutCache| {
        d.insert_text(&Pos::body(0, 40), "x", &Default::default()).unwrap();
        layout(&d, c, &LayoutOptions::default())
    };
    type_one(&mut c);
    let (one, made) = (c.len(), c.made);
    assert!(made > len * std::mem::size_of::<para::Cluster>(), "{made} bytes counted for {len} characters");
    for _ in 0..4 {
        type_one(&mut c);
    }
    assert!(c.len() > 4 * (one - 2), "the last letters' layouts are kept: {} of {one} each", c.len());
    assert!(c.made > 4 * (made - made / 4), "and counted: {} bytes, {made} for the first", c.made);
    // As after so many letters more.
    c.made = crate::cache::MAX_UNUSED_BYTES;
    let l = type_one(&mut c);
    assert!(c.len() <= one + 1, "{} layouts, {one} in use", c.len());
    assert_eq!(c.made, 0);
    for block in [0, 1] {
        for pl in layouts_of(&l, block) {
            assert!(c.paras.values().any(|k| std::sync::Arc::ptr_eq(k, pl)), "a layout shown stays");
        }
    }
}
