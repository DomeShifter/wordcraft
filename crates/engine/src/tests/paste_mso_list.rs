//! StarDocs card 366 (S3): Word's bullets and numbers in a pasted copy. Word writes a list item
//! as a plain paragraph with `mso-list:l0 level2 lfo1` in its style and the marker ("·", "o",
//! "1.", "a.") in a span that says `mso-list:Ignore`. They paste as real list paragraphs, at the
//! level Word gives, bulleted or numbered by the marker, and the marker is not part of the text.

use serde_json::{Value, json};
use wordcraft_doc::Block;
use wordcraft_doc::section::NumFormat;

use crate::Session;

fn s() -> Session {
    Session::new(wordcraft_doc::Document::new())
}

fn paste(s: &mut Session, html: &str) {
    let v: Value = json!({"html": html});
    s.run("edit.paste", &v).unwrap_or_else(|e| panic!("edit.paste: {e}"));
}

/// One Word list paragraph: `level` is Word's 1-based level, `marker` its bullet or number.
fn item(level: u8, marker: &str, text: &str) -> String {
    format!(
        "<p class=MsoListParagraphCxSpMiddle style='margin-left:{}in;text-indent:-.25in;mso-list:l0 level{level} lfo1'>\
         <![if !supportLists]><span style='font-family:Symbol'><span style='mso-list:Ignore'>{marker}\
         <span style='font:7.0pt \"Times New Roman\"'>&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp; </span></span></span><![endif]>{text}<o:p></o:p></p>",
        f32::from(level) * 0.5
    )
}

/// Every body paragraph: its text and, for a list item, (numbered?, 0-based level).
fn paras(s: &Session) -> Vec<(String, Option<(bool, u8)>)> {
    s.doc
        .body
        .iter()
        .filter_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None })
        .map(|p| {
            let list = p.props.numbering.filter(|n| n.num != 0).map(|n| {
                let format = s.doc.numbering.level(n.num, n.level).map(|l| l.format);
                (format.is_some_and(|f| f != NumFormat::Bullet), n.level)
            });
            (p.text.to_string(), list)
        })
        .collect()
}

#[test]
fn word_bullets_are_a_bulleted_list_without_the_marker_text() {
    let mut s = s();
    paste(&mut s, &format!("{}{}", item(1, "&middot;", "Apples"), item(1, "&middot;", "Pears")));
    assert_eq!(paras(&s), vec![("Apples".into(), Some((false, 0))), ("Pears".into(), Some((false, 0)))]);
}

#[test]
fn word_numbers_are_a_numbered_list() {
    let mut s = s();
    paste(&mut s, &format!("{}{}{}", item(1, "1.", "One"), item(1, "2.", "Two"), item(1, "3.", "Three")));
    assert_eq!(
        paras(&s),
        vec![("One".into(), Some((true, 0))), ("Two".into(), Some((true, 0))), ("Three".into(), Some((true, 0)))]
    );
}

#[test]
fn word_levels_give_three_nesting_levels() {
    let mut s = s();
    paste(&mut s, &format!("{}{}{}{}", item(1, "1.", "Top"), item(2, "a.", "Middle"), item(3, "i.", "Deep"), item(1, "2.", "Top again")));
    assert_eq!(
        paras(&s),
        vec![
            ("Top".into(), Some((true, 0))),
            ("Middle".into(), Some((true, 1))),
            ("Deep".into(), Some((true, 2))),
            ("Top again".into(), Some((true, 0))),
        ]
    );
}

#[test]
fn word_bullets_can_nest_with_the_circle_and_square_markers() {
    let mut s = s();
    paste(&mut s, &format!("{}{}{}", item(1, "&middot;", "A"), item(2, "o", "B"), item(3, "&sect;", "C")));
    assert_eq!(paras(&s), vec![("A".into(), Some((false, 0))), ("B".into(), Some((false, 1))), ("C".into(), Some((false, 2)))]);
}

#[test]
fn a_plain_paragraph_between_two_lists_stays_plain() {
    let mut s = s();
    paste(&mut s, &format!("{}<p class=MsoNormal>Between the lists</p>{}", item(1, "&middot;", "Before"), item(1, "1.", "After")));
    assert_eq!(
        paras(&s),
        vec![("Before".into(), Some((false, 0))), ("Between the lists".into(), None), ("After".into(), Some((true, 0)))]
    );
}

#[test]
fn a_marker_does_not_leak_into_the_next_plain_paragraph() {
    let mut s = s();
    paste(&mut s, &format!("{}<p>Plain</p>", item(1, "1.", "Item")));
    assert_eq!(paras(&s), vec![("Item".into(), Some((true, 0))), ("Plain".into(), None)]);
}
