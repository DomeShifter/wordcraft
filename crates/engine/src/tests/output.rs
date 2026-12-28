//! StarDocs card 648: a PDF, by whichever way it is made, shows the text as it was before the open
//! suggestions. Each case makes the PDFs of a document, suggests something, and makes them again.

use serde_json::json;
use wordcraft_doc::{Document, Path, Pos, StoryRef};

use crate::Session;

fn run(s: &mut Session, id: &str, v: serde_json::Value) {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id} {v}: {e}"));
}

/// Ana's document of `text`, Suggesting still off.
fn written(text: &str) -> Session {
    let mut s = Session::new(Document::new());
    s.view.proofing = false;
    run(&mut s, "document.setText", json!({"text": text}));
    s.author = "Ana".into();
    s
}

fn suggesting(s: &mut Session) {
    run(s, "review.trackChanges", json!({"value": true}));
}

fn select(s: &mut Session, (b0, o0): (usize, usize), (b1, o1): (usize, usize)) {
    run(s, "select.range", json!({"anchor": {"block": b0, "off": o0}, "focus": {"block": b1, "off": o1}}));
}

fn insert(s: &mut Session, text: &str) {
    run(s, "text.insert", json!({"text": text}));
}

/// `pdf` without what the clock and the file's own number write into it, and without the hidden
/// names of a contents list's bookmarks (where its links lead stays).
fn timeless(pdf: &[u8]) -> Vec<u8> {
    let mut out = pdf.to_vec();
    for (start, end) in [
        ("/CreationDate", ")"),
        ("/ModDate", ")"),
        ("<xmp:CreateDate>", "<"),
        ("<xmp:ModifyDate>", "<"),
        ("<xmpMM:InstanceID>", "<"),
        ("<xmpMM:DocumentID>", "<"),
        ("/ID[", "]"),
        ("#_Toc", ")"),
    ] {
        let mut from = 0;
        while let Some(at) = find(&out[from..], start.as_bytes()).map(|n| from + n + start.len()) {
            let to = find(&out[at..], end.as_bytes()).map_or(out.len(), |n| at + n);
            out[at..to].fill(b' ');
            from = to;
        }
    }
    out
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The PDF of every way there is, each by its own command or function.
fn every_way(s: &mut Session) -> Vec<(&'static str, Vec<u8>)> {
    let opts = crate::cmd::file::export_options(s, &json!({}));
    let mut out = vec![
        ("print_pdf", s.print_pdf(&json!({})).unwrap().0),
        ("print_job_pdf", s.print_job_pdf(&json!({})).unwrap().0),
        ("save_bytes_with", crate::io::save_bytes_with("x.pdf", &s.doc, None, &opts).unwrap()),
    ];
    let dir = std::env::temp_dir().join(format!("wc-output-{}-{:?}", std::process::id(), std::thread::current().id()));
    std::fs::create_dir_all(&dir).unwrap();
    for id in ["file.exportPdf", "file.printPdf", "file.saveAs"] {
        let path = dir.join("copy.pdf");
        run(s, id, json!({"path": path.to_string_lossy()}));
        out.push((id, std::fs::read(&path).unwrap()));
    }
    let _ = std::fs::remove_dir_all(&dir);
    out.into_iter().map(|(name, pdf)| (name, timeless(&pdf))).collect()
}

/// `suggest` changes nothing in any PDF of `s`, and making them changes nothing in the document.
#[track_caller]
fn prints_as_before(s: &mut Session, suggest: impl Fn(&mut Session)) {
    let before = every_way(s);
    assert!(before == every_way(s), "the same document gives the same PDF");
    suggesting(s);
    suggest(s);
    assert!(!s.doc.revisions.is_empty(), "there is an open suggestion");
    // All of it but the date and person of the last save, which Save As always writes.
    let everything = |s: &Session| {
        let mut doc = s.doc.clone();
        doc.core = Default::default();
        serde_json::to_value(&doc).unwrap()
    };
    let document = everything(s);
    let wrong: Vec<&str> = every_way(s).iter().zip(&before).filter(|(a, b)| a != b).map(|(a, _)| a.0).collect();
    assert!(wrong.is_empty(), "these show the suggestions: {wrong:?}");
    assert!(everything(s) == document, "the document itself is unchanged");
}

#[test]
fn a_pdf_has_the_words_from_before_the_suggestions() {
    prints_as_before(&mut written("One two three.\nLast line."), |s| {
        select(s, (0, 4), (0, 7));
        insert(s, "2");
        run(s, "caret.docEnd", json!({}));
        insert(s, " More.");
        run(s, "text.newParagraph", json!({}));
        insert(s, "A new paragraph.");
    });
}

#[test]
fn a_pdf_joins_a_split_paragraph_again() {
    prints_as_before(&mut written("One two three.\nLast line."), |s| {
        select(s, (0, 4), (0, 4));
        run(s, "text.newParagraph", json!({}));
    });
}

#[test]
fn a_pdf_has_the_header_from_before_the_suggestions() {
    let mut s = written("Body.");
    run(&mut s, "insert.header", json!({"text": "Yearly report"}));
    prints_as_before(&mut s, |s| {
        run(s, "insert.editHeader", json!({}));
        run(s, "caret.docEnd", json!({}));
        insert(s, " draft");
        run(s, "insert.closeHeader", json!({}));
    });
}

#[test]
fn a_pdf_leaves_out_a_suggested_note_with_its_number() {
    let mut s = written("One two three.\nLast line.");
    select(&mut s, (1, 4), (1, 4));
    run(&mut s, "references.footnote", json!({"text": "An old note"}));
    prints_as_before(&mut s, |s| {
        select(s, (0, 3), (0, 3));
        run(s, "references.footnote", json!({}));
        insert(s, "A suggested note");
    });
}

#[test]
fn a_pdf_has_a_notes_words_from_before_the_suggestions() {
    let mut s = written("One two three.");
    select(&mut s, (0, 3), (0, 3));
    run(&mut s, "references.footnote", json!({"text": "An old note"}));
    prints_as_before(&mut s, |s| {
        let note = *s.doc.parts.keys().next().unwrap();
        let path = Path::top(0);
        let off = s.doc.para(StoryRef::Part(note), &path).unwrap().len();
        s.sel = crate::Selection::caret(Pos { story: StoryRef::Part(note), path, off });
        insert(s, " and more");
    });
}

#[test]
fn a_pdf_leaves_out_a_suggested_row() {
    let mut s = written("Before.\n");
    select(&mut s, (1, 0), (1, 0));
    run(&mut s, "insert.table", json!({"rows": 2, "cols": 2}));
    insert(&mut s, "Name");
    prints_as_before(&mut s, |s| {
        run(s, "table.insertRowBelow", json!({}));
        insert(s, "Suggested");
    });
}

/// "1." and "2." are automatic numbers: the rows look filled, so they are somebody's.
#[test]
fn a_row_with_an_automatic_number_stays() {
    let mut s = written("Before.\n");
    select(&mut s, (1, 0), (1, 0));
    run(&mut s, "insert.table", json!({"rows": 3, "cols": 2}));
    let cell = |row: u32, col: u32| Pos { story: StoryRef::Body, path: Path(vec![1, row, col, 0]), off: 0 };
    let at = |s: &mut Session, p: Pos| s.sel = crate::Selection { anchor: p.clone(), focus: p };
    at(&mut s, cell(0, 1));
    insert(&mut s, "Name");
    for row in [1, 2] {
        at(&mut s, cell(row, 0));
        run(&mut s, "para.numbering", json!({}));
    }
    prints_as_before(&mut s, |s| {
        at(s, cell(1, 1));
        insert(s, "Suggested");
    });
    assert_eq!(s.for_output(false).unwrap().doc.table(StoryRef::Body, &Path::top(1)).unwrap().rows.len(), 3);
}

#[test]
fn a_pdf_leaves_out_a_suggested_table() {
    prints_as_before(&mut written("Before.\n\nAfter."), |s| {
        select(s, (1, 0), (1, 0));
        run(s, "insert.table", json!({"rows": 2, "cols": 2}));
        insert(s, "Suggested");
    });
}

#[test]
fn a_pdf_has_moved_text_in_its_old_place() {
    prints_as_before(&mut written("First one.\nSecond one.\nThird one."), |s| {
        select(s, (1, 0), (2, 0));
        run(s, "edit.cut", json!({}));
        run(s, "caret.set", json!({"pos": {"block": 0, "off": 0}}));
        run(s, "edit.paste", json!({}));
    });
}

#[test]
fn a_pdf_has_the_old_formatting() {
    prints_as_before(&mut written("One two three.\nLast line."), |s| {
        select(s, (0, 4), (0, 7));
        run(s, "format.bold", json!({}));
        select(s, (1, 0), (1, 4));
        run(s, "para.heading1", json!({}));
    });
}

/// Three chapters, the last two on pages of their own, under a contents list.
fn chapters() -> Session {
    let mut s = written("Contents\nFirst chapter\nText.\u{c}\nSecond chapter\nText.\u{c}\nThird chapter\nText.");
    for b in [1, 3, 5] {
        select(&mut s, (b, 0), (b, 0));
        run(&mut s, "para.heading1", json!({}));
    }
    select(&mut s, (0, 8), (0, 8));
    run(&mut s, "text.newParagraph", json!({}));
    run(&mut s, "references.toc", json!({}));
    s
}

/// The block that reads `text`, besides the marks a contents list leaves in a heading.
fn block_of(s: &Session, text: &str) -> usize {
    s.doc.body.iter().rposition(|b| b.as_para().is_some_and(|p| p.text.replace('\u{fffc}', "") == text)).unwrap_or_else(|| panic!("no {text}"))
}

/// The three lists of [`with_lists`], line by line as they show, from the top of the text.
fn list_lines(s: &Session) -> Vec<String> {
    let end = block_of(s, "First chapter");
    s.doc.body.iter().take(end).filter_map(|b| b.as_para()).map(|p| p.plain_text()).collect()
}

/// [`chapters`] with a contents list one line of which was changed by hand, a list of figures whose
/// caption style has its id in another language and an entry that is no caption, and an index.
fn with_lists() -> Session {
    let mut s = chapters();
    let at = block_of(&s, "Second chapter");
    let line = s.doc.body.iter().position(|b| b.as_para().is_some_and(|p| p.plain_text().starts_with("Second chapter\t"))).unwrap();
    assert!(line < at);
    // The words of the caption and the index come from the last chapter's text.
    let end = s.doc.body.len() - 1;
    select(&mut s, (end, 5), (end, 5));
    run(&mut s, "text.newParagraph", json!({}));
    insert(&mut s, "Figure 1 Boats");
    let mut style = s.doc.styles.get("Caption").unwrap().clone();
    style.id = "Beschriftung".into();
    style.name = "Beschriftung".into();
    std::sync::Arc::make_mut(&mut s.doc.styles).styles.push(style);
    s.doc.para_mut(StoryRef::Body, &Path::top(end + 1)).unwrap().props.style = Some("Caption".into());
    select(&mut s, (end, 0), (end, 4));
    run(&mut s, "references.markEntry", json!({}));
    let first = block_of(&s, "First chapter");
    for (id, v) in [("references.tableOfFigures", json!({})), ("references.index", json!({}))] {
        let first = block_of(&s, "First chapter");
        s.doc.insert_block(StoryRef::Body, &Path::top(first), wordcraft_doc::Block::Para(wordcraft_doc::Paragraph::new())).unwrap();
        select(&mut s, (first, 0), (first, 0));
        run(&mut s, id, v);
    }
    assert!(block_of(&s, "First chapter") > first + 3, "both lists have a line: {:?}", list_lines(&s));
    // Now the caption is one an update would not find, and a contents line reads as somebody made it.
    s.doc.para_mut(StoryRef::Body, &Path::top(s.doc.body.len() - 1)).unwrap().props.style = Some("Beschriftung".into());
    select(&mut s, (line, 0), (line, 6));
    insert(&mut s, "Best");
    s
}

#[test]
fn every_list_keeps_its_lines_with_a_suggestion_elsewhere() {
    let mut s = with_lists();
    let before = list_lines(&s);
    for line in ["Best chapter\t", "Figure 1 Boats\t", "Text, "] {
        assert!(before.iter().any(|l| l.starts_with(line)), "{line}: {before:?}");
    }
    prints_as_before(&mut s, |s| {
        let at = block_of(s, "Second chapter") + 1;
        select(s, (at, 0), (at, 0));
        insert(s, "Suggested ");
        run(s, "text.pageBreak", json!({}));
    });
    assert_eq!(list_lines(&s), before);
    assert_eq!(list_lines(&s.for_output(false).unwrap()), before);
}

/// `\b` lists a part of the document, which an update does not read.
#[test]
fn a_contents_list_of_a_part_stays_as_it_stands() {
    let mut s = chapters();
    let third = s.doc.body.iter().position(|b| b.as_para().is_some_and(|p| p.plain_text().starts_with("Third chapter\t"))).unwrap();
    s.doc.remove_block(StoryRef::Body, &Path::top(third)).unwrap();
    for i in 0..s.doc.body.len() {
        let p = Path::top(i);
        let Ok(para) = s.doc.para_mut(StoryRef::Body, &p) else { continue };
        for o in &mut para.objects {
            if let wordcraft_doc::para::InlineObject::Field { instr, .. } = o
                && instr.trim_start().starts_with("TOC")
            {
                instr.push_str(" \\b part");
            }
        }
        para.touch();
    }
    let before = list_lines(&s);
    prints_as_before(&mut s, |s| {
        let at = block_of(s, "Third chapter");
        select(s, (at, 0), (at, 0));
        insert(s, "Very ");
    });
    assert_eq!(list_lines(&s.for_output(false).unwrap()), before);
}

/// A list updated while suggestions were open keeps the suggested line, as the README says, until
/// the fields are updated for the print.
#[test]
fn a_list_drops_a_suggested_chapter_when_the_fields_are_updated() {
    let mut s = chapters();
    suggesting(&mut s);
    let at = block_of(&s, "Second chapter");
    select(&mut s, (at, 0), (at, 0));
    insert(&mut s, "Costs");
    run(&mut s, "text.newParagraph", json!({}));
    run(&mut s, "references.updateToc", json!({}));
    let costs = |update: bool| s.for_output(update).unwrap().doc.plain_text(StoryRef::Body).matches("Costs").count();
    assert_eq!((costs(false), costs(true)), (1, 0));
}

/// A pasted table goes whole, also when its cells have automatic numbers or bullets.
#[test]
fn a_pdf_leaves_out_a_pasted_table_with_a_numbered_or_a_bulleted_cell() {
    for list in ["para.numbering", "para.bullets"] {
        let mut from = written("Above.\n\nBelow.");
        select(&mut from, (1, 0), (1, 0));
        run(&mut from, "insert.table", json!({"rows": 2, "cols": 2}));
        insert(&mut from, "Pasted");
        run(&mut from, list, json!({}));
        run(&mut from, "select.all", json!({}));
        run(&mut from, "edit.copy", json!({}));
        let mut s = written("Before.\n\nAfter.");
        prints_as_before(&mut s, |s| {
            s.clipboard.clone_from(&from.clipboard);
            select(s, (1, 0), (1, 0));
            run(s, "edit.paste", json!({}));
            assert!(s.doc.body.iter().any(|b| b.as_table().is_some()), "the table is there");
        });
        assert!(s.for_output(false).unwrap().doc.body.iter().all(|b| b.as_table().is_none()), "{list}: the table goes");
    }
}

#[test]
fn this_page_is_the_page_of_the_caret_with_suggestions_before_it() {
    let mut s = written("One.\u{c}\nTwo.\u{c}\nThree.");
    let job = json!({"range": "current"});
    select(&mut s, (1, 2), (1, 2));
    let before = timeless(&s.print_pdf(&job).unwrap().0);
    suggesting(&mut s);
    select(&mut s, (0, 0), (0, 0));
    for _ in 0..80 {
        insert(&mut s, "Suggested.");
        run(&mut s, "text.newParagraph", json!({}));
    }
    let two = block_of(&s, "Two.\u{c}");
    select(&mut s, (two, 2), (two, 2));
    let lay = s.export_layout();
    assert!(s.current_pages(&lay).0 > 1, "the suggestions push the caret's page on");
    assert!(timeless(&s.print_pdf(&job).unwrap().0) == before, "page 2 of the old text");
}

/// What the first field of the text shows.
fn field(s: &Session) -> String {
    let mut fields = s.doc.body.iter().filter_map(|b| b.as_para()).flat_map(|p| &p.objects);
    let found = fields.find_map(|o| match o {
        wordcraft_doc::para::InlineObject::Field { result, .. } => Some(result.clone()),
        _ => None,
    });
    found.expect("a field")
}

#[test]
fn fields_are_brought_up_to_date_in_the_copy_only_and_only_when_asked() {
    let mut s = written("By .");
    s.doc.core.creator = "Old".into();
    select(&mut s, (0, 3), (0, 3));
    run(&mut s, "insert.field", json!({"instr": "AUTHOR"}));
    s.doc.core.creator = "Ada".into();
    suggesting(&mut s);
    insert(&mut s, "Suggested");
    assert_eq!(field(&s.for_output(false).unwrap()), "Old");
    let copy = s.for_output(true).unwrap();
    assert_eq!(field(&copy), "Ada");
    assert!(copy.doc.revisions.is_empty(), "bringing it up to date is no suggestion");
    assert!(!copy.doc.plain_text(StoryRef::Body).contains("Suggested"));
    assert_eq!(field(&s), "Old");
}

#[test]
fn the_caret_in_a_note_that_goes_is_where_its_number_was() {
    let mut s = written("Zero.\nOne two three.");
    suggesting(&mut s);
    select(&mut s, (1, 0), (1, 0));
    insert(&mut s, "Suggested ");
    select(&mut s, (1, 13), (1, 13));
    run(&mut s, "references.footnote", json!({}));
    insert(&mut s, "A suggested note");
    assert!(matches!(s.sel.focus.story, StoryRef::Part(_)), "typing in the note");
    let copy = s.for_output(false).unwrap();
    assert_eq!(copy.sel, crate::Selection::caret(Pos { story: StoryRef::Body, path: Path::top(1), off: 3 }));
}

#[test]
fn a_comment_on_a_suggested_heading_leaves_the_next_paragraph_its_style() {
    let mut s = written("First.\nLast.");
    let style = |s: &Session| s.doc.body[0].as_para().unwrap().props.style.clone();
    let plain = style(&s);
    suggesting(&mut s);
    select(&mut s, (0, 0), (0, 0));
    insert(&mut s, "Suggested");
    run(&mut s, "text.newParagraph", json!({}));
    // As a pasted heading has it: a style of its own from the start, not a suggested change of one.
    s.doc.para_mut(StoryRef::Body, &Path::top(0)).unwrap().props.style = Some("Heading1".into());
    select(&mut s, (0, 0), (0, 9));
    run(&mut s, "review.newComment", json!({"text": "Why?"}));
    select(&mut s, (1, 3), (1, 3));
    let copy = s.for_output(false).unwrap();
    assert_eq!(copy.doc.plain_text(StoryRef::Body).replace('\u{fffc}', "").trim_end(), "First.\nLast.");
    assert_eq!(style(&copy), plain);
    assert_eq!(copy.sel.focus.path, Path::top(0));
    let p = copy.doc.body[0].as_para().unwrap();
    assert_eq!(p.text[..copy.sel.focus.off].trim_start_matches('\u{fffc}'), "Fir", "the caret is behind the same letters");
}

#[test]
fn a_row_of_a_merged_cell_stays_without_its_suggested_words() {
    let mut s = written("Before.\n");
    select(&mut s, (1, 0), (1, 0));
    run(&mut s, "insert.table", json!({"rows": 2, "cols": 2}));
    insert(&mut s, "Name");
    let table = Path(vec![1]);
    let rows = &mut s.doc.table_mut(StoryRef::Body, &table).unwrap().rows;
    rows[0].cells[0].props.vmerge = wordcraft_doc::props::VMerge::Restart;
    rows[1].cells[0].props.vmerge = wordcraft_doc::props::VMerge::Continue;
    suggesting(&mut s);
    s.sel = crate::Selection::caret(Pos { story: StoryRef::Body, path: Path(vec![1, 1, 1, 0]), off: 0 });
    insert(&mut s, "Suggested");
    let copy = s.for_output(false).unwrap();
    assert_eq!(copy.doc.table(StoryRef::Body, &table).unwrap().rows.len(), 2);
    let text = copy.doc.plain_text(StoryRef::Body);
    assert!(text.contains("Name") && !text.contains("Suggested"), "{text}");
}

#[test]
fn the_strict_check_reads_the_text_from_before_the_suggestions() {
    let mut s = written("One two three.");
    let check = |s: &mut Session| s.run("file.strictReport", &json!({})).unwrap();
    let before = check(&mut s);
    suggesting(&mut s);
    // A letter no built-in font has.
    insert(&mut s, "\u{e123}");
    assert_eq!(check(&mut s), before);
}
