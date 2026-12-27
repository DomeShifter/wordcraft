//! Card 625: a document's own colour font with a few emoji is used for those, and the host's for the
//! others. A program of its own: the font list is one for the process.
use wordcraft_doc::Document;
use wordcraft_fonts::{FontDb, OWN_COLOR_EMOJI};
use wordcraft_layout::display::{DisplayOptions, Draw, page_display};
use wordcraft_layout::{LayoutCache, LayoutOptions, layout};

const COLOR: &[u8] = include_bytes!("../../fonts/tests/emoji/ColorEmojiTest.ttf");

/// The test font without U+1F600 (that entry of its `cmap` names another character) and without the table
/// that joins signs, so a thumb with a skin tone is two pictures in it.
fn without_the_face() -> Vec<u8> {
    let (face, other) = ([0, 1, 0xF6, 0, 0, 1, 0xF6, 0], [0, 1, 0xFF, 0xFF, 0, 1, 0xFF, 0xFF]);
    let mut font = COLOR.to_vec();
    let at: Vec<usize> = font.windows(8).enumerate().filter(|(_, w)| *w == face).map(|(i, _)| i).collect();
    assert_eq!(at.len(), 1);
    font[at[0]..at[0] + 8].copy_from_slice(&other);
    let joins = font.windows(4).position(|w| w == b"GSUB").unwrap();
    font[joins + 3] = b'X';
    font
}

#[test]
fn each_emoji_comes_from_the_first_colour_font_that_has_it_as_one_picture() {
    let db = FontDb::global();
    assert_eq!(db.add_document_fonts(vec![(without_the_face(), "Apple Color Emoji".into())]), 1);
    assert!(db.color_emoji().is_none(), "a cut of a few emoji doesn't stand for a whole font");
    assert_eq!(db.add_document_fonts(vec![(COLOR.to_vec(), OWN_COLOR_EMOJI.into())]), 1);
    let d = Document::from_text("\u{1F386} \u{1F600} \u{1F44D}\u{1F3FD}");
    let l = layout(&d, &mut LayoutCache::new(), &LayoutOptions::default());
    let fonts: Vec<(String, String)> = page_display(&d, &l.pages[0], &DisplayOptions::default())
        .into_iter()
        .filter_map(|it| if let Draw::Glyphs { face, text, .. } = it { Some((text, face.family.clone())) } else { None })
        .filter(|(text, _)| !text.trim().is_empty())
        .collect();
    let want = [("\u{1F386}", "Apple Color Emoji"), ("\u{1F600}", OWN_COLOR_EMOJI), ("\u{1F44D}\u{1F3FD}", OWN_COLOR_EMOJI)]
        .map(|(t, f)| (t.to_string(), f.to_string()));
    assert_eq!(fonts, want);
}
