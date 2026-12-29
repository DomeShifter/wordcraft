//! Table rows added or deleted as a suggestion: `w:ins` and `w:del` in `w:trPr` (ECMA-376 Part 1
//! §17.13.5.17 and .13). The files are written by hand after the schema and what Word writes.

use std::io::{Read, Write};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn docx(body: &str) -> Vec<u8> {
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(r#"<w:document {W}><w:body>{body}</w:body></w:document>"#);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [("_rels/.rels", root.as_bytes()), ("word/document.xml", doc.as_bytes())] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// A table of one row for each of `trpr`, saved by us: its rows' `w:trPr`, revision ids left out.
fn saved(trpr: &[&str]) -> Vec<String> {
    let rows: String = trpr.iter().map(|p| format!("<w:tr>{p}<w:tc><w:p><w:r><w:t>Plant</w:t></w:r></w:p></w:tc></w:tr>")).collect();
    let mut bytes = docx(&format!("<w:tbl>{rows}</w:tbl><w:p/>"));
    // Twice, so that what we write is read again too.
    for _ in 0..2 {
        bytes = wordcraft_docx::write(&wordcraft_docx::read(&bytes).unwrap()).unwrap();
    }
    let mut xml = String::new();
    zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap().by_name("word/document.xml").unwrap().read_to_string(&mut xml).unwrap();
    let props = |row: &str| {
        let row = row.split("<w:tc>").next().unwrap_or_default();
        let mut out = String::new();
        let mut rest = row.find("<w:trPr>").map_or("", |at| &row[at..]);
        while let Some(at) = rest.find(" w:id=\"") {
            out.push_str(&rest[..at]);
            let id = &rest[at + 7..];
            rest = &id[id.find('"').unwrap() + 1..];
        }
        out + rest
    };
    xml.split("<w:tr>").skip(1).map(props).collect()
}

#[test]
fn an_added_and_a_deleted_row_keep_their_mark_author_and_date() {
    let rows = [
        r#"<w:trPr><w:ins w:id="1" w:author="Ana" w:date="2026-03-01T10:00:00Z"/></w:trPr>"#,
        r#"<w:trPr><w:del w:id="2" w:author="Bo" w:date="2026-03-02T11:00:00Z"/></w:trPr>"#,
        r#"<w:trPr><w:ins w:id="3" w:author="Ana" w:date="2026-03-01T10:00:00Z"/><w:del w:id="4" w:author="Bo" w:date="2026-03-02T11:00:00Z"/></w:trPr>"#,
        "",
    ];
    let same = [
        r#"<w:trPr><w:ins w:author="Ana" w:date="2026-03-01T10:00:00Z"/></w:trPr>"#,
        r#"<w:trPr><w:del w:author="Bo" w:date="2026-03-02T11:00:00Z"/></w:trPr>"#,
        r#"<w:trPr><w:ins w:author="Ana" w:date="2026-03-01T10:00:00Z"/><w:del w:author="Bo" w:date="2026-03-02T11:00:00Z"/></w:trPr>"#,
        "",
    ];
    assert_eq!(saved(&rows), same);
}

#[test]
fn a_mark_without_a_date_gets_none() {
    assert_eq!(saved(&[r#"<w:trPr><w:ins w:id="1" w:author="Ana"/></w:trPr>"#]), [r#"<w:trPr><w:ins w:author="Ana"/></w:trPr>"#]);
}

/// The schema's order: the row's own properties, `ins`, `del`, `trPrChange`.
#[test]
fn the_marks_stand_between_the_properties_and_the_change_of_them() {
    let row = r#"<w:trPr><w:cantSplit/><w:ins w:id="1" w:author="Ana"/><w:del w:id="2" w:author="Bo"/><w:trPrChange w:id="3" w:author="Cy"><w:trPr/></w:trPrChange></w:trPr>"#;
    let out = saved(&[row]).remove(0);
    let at = |s: &str| out.find(s).unwrap_or_else(|| panic!("no {s} in {out}"));
    assert!(at("<w:cantSplit") < at("<w:ins") && at("<w:ins") < at("<w:del") && at("<w:del") < at("<w:trPrChange"), "{out}");
    let old = &out[at("<w:trPrChange")..];
    assert!(!old.contains("<w:ins") && !old.contains("<w:del"), "the old properties hold no mark: {out}");
}
