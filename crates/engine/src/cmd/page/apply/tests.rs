//! Page Setup's own command: only what was given is written, and new sections break nothing.

use serde_json::json;
use wordcraft_doc::section::Columns;
use wordcraft_doc::{Paragraph, Path};

use super::*;
use crate::Selection;

const A4: (f32, f32) = (595.28, 841.89);

fn words(text: &str) -> Paragraph {
    Paragraph::with_text(text, Default::default())
}

fn at(block: usize, off: usize) -> Pos {
    Pos { story: StoryRef::Body, path: Path::top(block), off }
}

fn session(lines: &str) -> Session {
    Session::new(Document::from_text(lines))
}

/// Ends a section at each of `ends` with the settings the document has, changed by `f` (which
/// gets the section's index, the last one included).
fn with_sections(s: &mut Session, ends: &[usize], f: impl Fn(usize, &mut SectionProps)) {
    let base = s.doc.last_section.clone();
    for (i, end) in ends.iter().enumerate() {
        let mut x = base.clone();
        f(i, &mut x);
        s.doc.para_mut(StoryRef::Body, &Path::top(*end)).unwrap().section = Some(Box::new(x));
    }
    f(ends.len(), &mut s.doc.last_section);
}

/// Three sections: upright, wide, upright, on A4, each with other margins and an own header.
fn report() -> Session {
    let mut s = session("a\nb\nc\nd\ne\nf");
    with_sections(&mut s, &[1, 3], |i, x| {
        (x.page_w, x.page_h) = if i == 1 { (A4.1, A4.0) } else { A4 };
        x.landscape = i == 1;
        (x.margin_top, x.margin_bottom) = (40.0 + i as f32, 50.0 + i as f32);
        (x.margin_left, x.margin_right) = (60.0 + i as f32, 70.0 + i as f32);
        x.page_num_start = Some(i as u32 + 3);
        x.title_page = i == 0;
    });
    s
}

fn sections(s: &Session) -> Vec<SectionProps> {
    s.doc.sections().into_iter().map(|(_, x)| x.clone()).collect()
}

fn ends(s: &Session) -> Vec<usize> {
    s.doc.sections().iter().map(|(end, _)| *end).collect()
}

fn text(s: &Session) -> Vec<String> {
    s.doc.body.iter().map(|b| b.as_para().map_or("[table]".into(), |p| p.text.to_string())).collect()
}

fn set(s: &mut Session, target: serde_json::Value, patch: serde_json::Value) -> serde_json::Value {
    s.run("layout.applyPage", &json!({"target": target, "patch": patch})).unwrap()
}

/// No page without anything on it.
fn no_empty_page(s: &mut Session) -> usize {
    let pages = s.layout().pages.clone();
    for (i, page) in pages.iter().enumerate() {
        assert!(!page.items.is_empty(), "page {} is empty", i + 1);
    }
    pages.len()
}

fn table() -> Block {
    let mut s = session("");
    s.run("insert.table", &json!({"rows": 2, "cols": 2})).unwrap();
    s.doc.body.iter().find(|b| b.as_table().is_some()).map(|b| (**b).clone()).unwrap()
}

/// A document of paragraphs, tables ("[table]") and captions ("Caption: …").
fn mixed(blocks: &[&str]) -> Session {
    let mut s = session(&vec!["x"; blocks.len()].join("\n"));
    for (i, what) in blocks.iter().enumerate() {
        let new = match *what {
            "[table]" => table(),
            t if t.starts_with("Caption") => Block::Para(words(t).styled("Caption")),
            t => Block::Para(words(t)),
        };
        s.doc.body[i] = std::sync::Arc::new(new);
    }
    s
}

fn cell(block: usize) -> Pos {
    let s = mixed(&["[table]", ""]);
    let mut path = s.doc.para_paths(StoryRef::Body).into_iter().find(|p| p.depth() > 0).unwrap();
    path.0[0] = block as u32;
    Pos { story: StoryRef::Body, path, off: 0 }
}

#[test]
fn only_the_given_values_are_written_to_every_section() {
    for (patch, f) in [
        (json!({"left": 90.0}), (|x| x.margin_left = 90.0) as fn(&mut SectionProps)),
        (json!({"valign": "bottom"}), |x| x.valign = PageVAlign::Bottom),
        (json!({"gutter": 9.0}), |x| x.gutter = 9.0),
        (json!({"paper": [612.0, 792.0]}), |x| (x.page_w, x.page_h) = if x.landscape { (792.0, 612.0) } else { (612.0, 792.0) }),
        (json!({"landscape": true}), |x| (x.page_w, x.page_h, x.landscape) = (A4.1, A4.0, true)),
    ] {
        let mut s = report();
        let mut want = sections(&s);
        want.iter_mut().for_each(f);
        assert_eq!(set(&mut s, json!("document"), patch.clone())["changed"], true);
        assert_eq!(sections(&s), want, "{patch}");
        assert_eq!(text(&s), ["a", "b", "c", "d", "e", "f"]);
    }
}

#[test]
fn one_section_is_the_only_one_that_changes() {
    let mut s = report();
    let mut want = sections(&s);
    want[1].margin_top = 99.0;
    set(&mut s, json!({"section": 1}), json!({"top": 99.0}));
    assert_eq!(sections(&s), want);
}

#[test]
fn what_is_there_already_changes_nothing() {
    let mut s = report();
    let (before, depth, rev) = (sections(&s), s.undo_depth(), s.rev());
    for (target, patch) in [
        (json!("document"), json!({})),
        (json!("document"), json!({"paper": [595.3, 841.9], "mirror": false})),
        (json!({"section": 1}), json!({"landscape": true, "top": 41.02})),
        (json!({"blocks": [4, 4]}), json!({"landscape": false})),
    ] {
        assert_eq!(set(&mut s, target, patch)["changed"], false);
    }
    assert_eq!((s.undo_depth(), s.rev()), (depth, rev));
    assert_eq!(sections(&s), before);
}

#[test]
fn a_paragraph_in_the_middle_gets_a_page_of_its_own() {
    let mut s = session("a\nb\nc\nd\ne");
    s.run("insert.header", &json!({})).unwrap();
    s.run("insert.closeHeader", &json!({})).unwrap();
    s.doc.last_section.page_num_start = Some(5);
    s.doc.last_section.title_page = true;
    let old = s.doc.last_section.clone();
    assert!(old.headers != HeaderSet::default(), "the document has a header");
    s.sel = Selection { anchor: at(2, 0), focus: at(2, 1) };
    let (before, sel) = (s.doc.clone(), s.sel.clone());
    set(&mut s, json!({"blocks": [2, 2]}), json!({"landscape": true}));
    assert_eq!((ends(&s), text(&s)), (vec![1, 2, 4], vec!["a".into(), "b".into(), "c".into(), "d".into(), "e".into()] as Vec<String>));
    let [first, wide, rest] = &sections(&s)[..] else { panic!("three sections") };
    assert_eq!(*first, old, "the first piece is as it was");
    for x in [wide, rest] {
        assert_eq!((x.start, x.page_num_start, x.title_page), (SectionStart::NextPage, None, false));
        assert_eq!((&x.headers, &x.footers), (&HeaderSet::default(), &HeaderSet::default()), "linked to the piece before");
    }
    assert_eq!((wide.page_w, wide.page_h, rest.page_w), (old.page_h, old.page_w, old.page_w));
    assert_eq!((wide.margin_top, wide.margin_left), (old.margin_top, old.margin_left), "margins stay on their sides");
    assert_eq!(s.sel, sel);
    assert_eq!(no_empty_page(&mut s), 3);
    let numbers: Vec<u32> = s.layout().pages.iter().map(|p| p.number).collect();
    assert_eq!(numbers, [5, 6, 7]);
    s.run("edit.undo", &json!({})).unwrap();
    assert_eq!((s.doc.body.clone(), s.doc.last_section.clone()), (before.body, before.last_section), "one Undo");
}

#[test]
fn the_ends_of_the_document_and_of_sections_need_no_mark() {
    for (range, want) in [([0, 0], vec![0, 5]), ([5, 5], vec![4, 5]), ([0, 5], vec![5])] {
        let mut s = session("a\nb\nc\nd\ne\nf");
        set(&mut s, json!({"blocks": range}), json!({"left": 90.0}));
        assert_eq!(ends(&s), want, "{range:?}");
        assert_eq!(no_empty_page(&mut s), want.len());
    }
    // A selection over the break of two sections: the last block of one, the first of the next.
    let mut s = report();
    set(&mut s, json!({"blocks": [1, 2]}), json!({"left": 90.0}));
    assert_eq!(ends(&s), [0, 1, 2, 3, 5]);
    let left: Vec<f32> = sections(&s).iter().map(|x| x.margin_left).collect();
    assert_eq!(left, [60.0, 90.0, 90.0, 61.0, 62.0]);
}

#[test]
fn page_breaks_by_hand_leave_no_empty_page() {
    for (lines, range) in [
        (["a", "b\u{c}", "wide", "d"], [2, 2]),
        (["a", "\u{c}", "wide", "d"], [2, 2]),
        (["a", "b", "\u{c}wide", "d"], [2, 2]),
        (["a", "b", "wide\u{c}", "d"], [2, 2]),
        (["a", "b", "wide", "\u{c}d"], [2, 2]),
    ] {
        let mut s = session("a\nb\nc\nd");
        for (i, line) in lines.iter().enumerate() {
            s.doc.body[i] = std::sync::Arc::new(Block::Para(words(line)));
        }
        s.sel = Selection::caret(at(2, lines[2].len()));
        set(&mut s, json!({"blocks": range}), json!({"landscape": true}));
        assert_eq!(no_empty_page(&mut s), 3, "{lines:?}");
        assert!(text(&s).iter().all(|t| !t.contains('\u{c}')), "{lines:?}");
        let end = s.doc.para(StoryRef::Body, &Path::top(2)).unwrap().text.len();
        assert_eq!(s.sel.focus, at(2, end), "the cursor stays on the text: {lines:?}");
    }
    // One further away stays.
    let mut s = session("a\nb\nc\nd");
    s.doc.body[0] = std::sync::Arc::new(Block::Para(words("a\u{c}")));
    set(&mut s, json!({"blocks": [2, 2]}), json!({"landscape": true}));
    assert_eq!(text(&s)[0], "a\u{c}");
}

#[test]
fn a_table_gets_a_page_of_its_own() {
    // (blocks, the table, the text after, pages)
    for (blocks, i, want, pages) in [
        (&["a", "[table]", "", "b"][..], 1, vec!["a", "[table]", "", "b"], 3),
        (&["a", "[table]", "b"], 1, vec!["a", "[table]", "", "b"], 3),
        (&["a", "[table]", "[table]", "b"], 1, vec!["a", "[table]", "", "[table]", "b"], 3),
        (&["a", "[table]", "[table]", ""], 2, vec!["a", "[table]", "", "[table]", ""], 2),
        (&["[table]", ""], 0, vec!["[table]", ""], 1),
        (&["a", "Caption 1", "[table]", "", "b"], 2, vec!["a", "Caption 1", "[table]", "", "b"], 3),
        (&["a", "[table]", "Caption 1", "b"], 1, vec!["a", "[table]", "Caption 1", "b"], 3),
    ] {
        let mut s = mixed(blocks);
        s.sel = Selection::caret(cell(i));
        let i = info(&mut s);
        let (from, to) = i.table.expect("the cursor is in a table");
        assert_eq!(i.selected, None, "never both");
        set(&mut s, json!({"blocks": [from, to]}), json!({"landscape": true}));
        assert_eq!(text(&s), want, "{blocks:?}");
        assert_eq!(no_empty_page(&mut s), pages, "{blocks:?}");
        let (here, _) = selected_table(&s).expect("the cursor is still in the table");
        let n = s.doc.section_index_of(here);
        assert!(sections(&s)[n].page_w > sections(&s)[n].page_h, "its page is wide: {blocks:?}");
        assert_eq!(sections(&s).iter().filter(|x| x.page_w > x.page_h).count(), 1);
    }
}

#[test]
fn a_caption_belongs_to_the_table_on_its_side() {
    let above = mixed(&["Caption 1", "[table]", "Caption 2", "[table]", "b"]);
    assert_eq!((captions(&above.doc, 1), captions(&above.doc, 3)), ((true, false), (true, false)));
    let below = mixed(&["[table]", "Caption 1", "[table]", "Caption 2", "b"]);
    assert_eq!((captions(&below.doc, 0), captions(&below.doc, 2)), ((false, true), (false, true)));
}

#[test]
fn the_selection_stands_for_whole_paragraphs() {
    let mut s = session("a\nbbb\nccc\nd");
    let mut blocks = |a: Pos, b: Pos| {
        s.sel = Selection { anchor: a, focus: b };
        info(&mut s).selected
    };
    assert_eq!(blocks(at(1, 1), at(2, 1)), Some((1, 2)));
    assert_eq!(blocks(at(2, 1), at(1, 1)), Some((1, 2)), "backwards");
    assert_eq!(blocks(at(1, 0), at(2, 0)), Some((1, 1)), "the line before the cursor");
    assert_eq!(blocks(at(1, 1), at(1, 1)), None);
    assert_eq!(blocks(at(0, 0), at(3, 1)), None, "everything is Whole document");
}

#[test]
fn a_section_on_the_same_page_moves_to_the_next_when_its_paper_differs() {
    let same_page = || {
        let mut s = session("a\nb\nc");
        with_sections(&mut s, &[0, 1], |_, x| x.start = SectionStart::Continuous);
        s
    };
    let starts = |s: &Session| sections(s).iter().map(|x| x.start).collect::<Vec<_>>();
    use SectionStart::{Continuous, NextPage};
    let mut s = same_page();
    set(&mut s, json!({"section": 1}), json!({"landscape": true}));
    assert_eq!(starts(&s), [Continuous, NextPage, NextPage]);
    assert_eq!(no_empty_page(&mut s), 3);
    let mut s = same_page();
    set(&mut s, json!("document"), json!({"landscape": true, "left": 20.0}));
    assert_eq!(starts(&s), [Continuous; 3]);
    let mut s = same_page();
    set(&mut s, json!({"section": 1}), json!({"valign": "center"}));
    assert_eq!(starts(&s), [Continuous; 3], "paper and margins are the same");
}

#[test]
fn unequal_columns_share_the_new_width() {
    let mut s = session("a");
    let w = s.doc.last_section.text_width();
    s.doc.last_section.columns = Columns { count: 2, space: 36.0, separator: true, widths: vec![(w - 136.0, 36.0), (100.0, 0.0)] };
    set(&mut s, json!("document"), json!({"landscape": true}));
    let x = &s.doc.last_section;
    let c = &x.columns.widths;
    assert!((c.iter().map(|c| c.0 + c.1).sum::<f32>() - x.text_width()).abs() < 0.1, "{c:?} fill {}", x.text_width());
    assert!((c[1].0 / 100.0 - x.text_width() / w).abs() < 0.001);
}

#[test]
fn what_does_not_fit_writes_nothing() {
    let mut s = report();
    let before = sections(&s);
    for (target, patch) in [
        (json!("document"), json!({"top": 540.0, "valign": "center", "mirror": true})),
        (json!({"blocks": [0, 0]}), json!({"left": 560.0})),
        (json!("document"), json!({"paper": [100.0, 100.0]})),
        (json!("document"), json!({"paper": [1.0, 800.0]})),
        (json!("document"), json!({"left": -1.0})),
        (json!({"section": 3}), json!({"left": 9.0})),
        (json!({"blocks": [4, 6]}), json!({"left": 9.0})),
        (json!("document"), json!({"colour": 1})),
    ] {
        assert!(s.run("layout.applyPage", &json!({"target": target, "patch": patch})).is_err(), "{target} {patch}");
        assert_eq!((sections(&s), s.doc.settings.mirror_margins), (before.clone(), false));
    }
}

#[test]
fn another_revision_or_document_is_refused() {
    let mut s = report();
    let i = s.run("layout.pageInfo", &json!({})).unwrap();
    let call = json!({"target": "document", "patch": {"left": 90.0}, "document": i["document"], "revision": i["revision"]});
    s.run("text.insert", &json!({"text": "x"})).unwrap();
    let e = s.run("layout.applyPage", &call).unwrap_err().to_string();
    assert!(e.contains(STALE), "{e}");
    assert_eq!(sections(&s)[0].margin_left, 60.0);
}

#[test]
fn suggesting_makes_no_suggestion_of_it() {
    let mut s = report();
    s.run("review.trackChanges", &json!({"value": true})).unwrap();
    set(&mut s, json!("document"), json!({"left": 90.0}));
    let now = sections(&s);
    assert!(now.iter().all(|x| x.fmt_change.is_none() && x.margin_left == 90.0));
    s.run("review.rejectAll", &json!({})).unwrap();
    assert_eq!(sections(&s), now);
}

/// A change somebody else suggested stays theirs; rejecting it leaves ours.
#[test]
fn rejecting_an_older_suggestion_keeps_this_change() {
    let mut s = report();
    let mut old = s.doc.last_section.clone();
    old.valign = PageVAlign::Center;
    s.doc.revisions.push(wordcraft_doc::Revision { kind: wordcraft_doc::RevisionKind::Format, author: "A".into(), date: String::new(), move_name: None });
    s.doc.last_section.fmt_change = wordcraft_doc::props::PropChange::boxed(0, old);
    set(&mut s, json!("document"), json!({"left": 90.0}));
    s.run("review.rejectAll", &json!({})).unwrap();
    assert_eq!((s.doc.last_section.margin_left, s.doc.last_section.valign), (90.0, PageVAlign::Center));
}

#[test]
fn viewers_and_commenters_change_nothing_but_may_look() {
    for mode in ["view.viewing", "view.commenting"] {
        let mut s = report();
        s.run(mode, &json!({"value": true})).unwrap();
        assert!(s.run("layout.applyPage", &json!({"target": "document", "patch": {"left": 90.0}})).is_err(), "{mode}");
        assert_eq!(sections(&s)[0].margin_left, 60.0);
        assert!(s.run("layout.pageInfo", &json!({})).is_ok(), "{mode}");
    }
}

#[test]
fn pictures_and_tables_that_stop_fitting_are_counted() {
    let mut s = mixed(&["a", "[table]", "b"]);
    let room = s.doc.last_section.text_width();
    let Block::Table(t) = std::sync::Arc::make_mut(&mut s.doc.body[1]) else { panic!("a table") };
    (t.props.width, t.props.width_pct) = (Some(room), None);
    for (w, want) in [(room - 5.0, 1), (100.0, 0), (room + 50.0, 0)] {
        let picture = InlineObject::Image { media: "m".into(), w, h: 9.0, alt: String::new(), float: Default::default(), crop: [0.0; 4], fx: Default::default(), ole: None };
        let p = s.doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap();
        *p = words("a");
        p.insert_object(0, picture, &Default::default()).unwrap();
        let wide = |patch| too_wide(&s.doc, &plan(&s.doc, Target::Document, &patch));
        assert_eq!(wide(Patch { left: Some(120.0), ..Patch::default() }), (want, 1), "{w}");
        assert_eq!(wide(Patch { landscape: Some(true), ..Patch::default() }), (0, 0));
    }
}

#[test]
fn the_pages_of_each_section_are_told() {
    let mut s = report();
    let i = info(&mut s);
    let pages: Vec<_> = i.sections.iter().map(|x| x.pages).collect();
    assert_eq!(pages, [Some((1, 1)), Some((2, 2)), Some((3, 3))]);
    assert_eq!((i.sections[1].from, i.sections[1].to, i.sections[1].wide), (2, 3, true));
}
