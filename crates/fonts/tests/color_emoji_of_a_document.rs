//! Card 625: a document can bring a font of its own under the name of a colour emoji font. It never stands
//! in the way of the one the host brings. A program of its own: the font list is one for the process.
use wordcraft_fonts::{FontDb, OWN_COLOR_EMOJI};

const COLOR: &[u8] = include_bytes!("emoji/ColorEmojiTest.ttf");
const MONO: &[u8] = include_bytes!("emoji/MonoEmojiTest.ttf");

#[test]
fn a_documents_own_emoji_font_does_not_stand_in_the_way() {
    let db = FontDb::global();
    db.set_system_fallback(false);
    // One without colours, first in line, and one with the very name our font has by itself.
    assert_eq!(db.add_document_fonts(vec![(MONO.to_vec(), "Segoe UI Emoji".into()), (MONO.to_vec(), "Noto Color Emoji".into())]), 2);
    assert!(db.color_emoji().is_none() && db.color_emoji_faces().is_empty());
    assert_eq!(db.add_document_fonts(vec![(COLOR.to_vec(), OWN_COLOR_EMOJI.into())]), 1);
    assert_eq!(db.color_emoji().map(|f| f.family.clone()).as_deref(), Some(OWN_COLOR_EMOJI));
    assert!(db.fallback_text('\u{1F600}', u32::MAX, false, false).is_none(), "text never falls to any of them");
    // A document's own with colours comes first, for the emoji it has; ours is there for the others.
    assert_eq!(db.add_document_fonts(vec![(COLOR.to_vec(), "Apple Color Emoji".into())]), 1);
    let names: Vec<String> = db.color_emoji_faces().iter().map(|f| f.family.clone()).collect();
    assert_eq!(names, ["Apple Color Emoji", OWN_COLOR_EMOJI]);
}
