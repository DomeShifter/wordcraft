//! Which clusters are emoji (card 625). An emoji is drawn whole in the colour emoji font and takes
//! the same room whether that font has arrived or not, so a document never moves when it does.
//! The tables follow Unicode 18.0's emoji-test.txt.

use std::sync::atomic::{AtomicBool, Ordering};

/// Width of an emoji, and its line above and below the baseline, in ems: Noto Color Emoji's.
pub const EMOJI_ADVANCE: f64 = 1275.0 / 1024.0;
pub const EMOJI_ASCENT: f64 = 950.0 / 1024.0;
pub const EMOJI_DESCENT: f64 = 250.0 / 1024.0;

static MET: AtomicBool = AtomicBool::new(false);

/// Has any text laid out so far held an emoji? The host fetches the colour font when it has.
pub fn emoji_met() -> bool {
    MET.load(Ordering::Relaxed)
}

static MISSING: AtomicBool = AtomicBool::new(false);

/// The colour font can't be had: emoji are drawn in black and white, as text is, and not kept a place for.
pub fn color_font_missing() -> bool {
    MISSING.load(Ordering::Relaxed)
}

/// Returns what was said before. [`crate::FontDb::set_color_emoji_missing`] also has the text laid out again.
pub(crate) fn note_missing(missing: bool) -> bool {
    MISSING.swap(missing, Ordering::Relaxed)
}

/// Text being laid out holds an emoji.
pub fn note_emoji() {
    MET.store(true, Ordering::Relaxed);
}

/// Shown as an emoji by itself (Unicode's `Emoji_Presentation`, without the flag letters).
#[rustfmt::skip]
fn emoji_by_default(c: char) -> bool {
    matches!(
        u32::from(c),
        0x231A..=0x231B
            | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD..=0x25FE | 0x2614..=0x2615 | 0x2648..=0x2653 | 0x267F | 0x2693 | 0x26A1
            | 0x26AA..=0x26AB | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x26CE | 0x26D4 | 0x26EA | 0x26F2..=0x26F3 | 0x26F5 | 0x26FA | 0x26FD
            | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C | 0x274E | 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x27BF
            | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55 | 0x1F004 | 0x1F0CF | 0x1F18E | 0x1F191..=0x1F19A | 0x1F201 | 0x1F21A | 0x1F22F
            | 0x1F232..=0x1F236 | 0x1F238..=0x1F23A | 0x1F250..=0x1F251 | 0x1F300..=0x1F320 | 0x1F32D..=0x1F335 | 0x1F337..=0x1F37C
            | 0x1F37E..=0x1F393 | 0x1F3A0..=0x1F3CA | 0x1F3CF..=0x1F3D3 | 0x1F3E0..=0x1F3F0 | 0x1F3F4 | 0x1F3F8..=0x1F43E | 0x1F440
            | 0x1F442..=0x1F4FC | 0x1F4FF..=0x1F53D | 0x1F54B..=0x1F54E | 0x1F550..=0x1F567 | 0x1F57A | 0x1F595..=0x1F596 | 0x1F5A4
            | 0x1F5FB..=0x1F64F | 0x1F680..=0x1F6C5 | 0x1F6CC | 0x1F6D0..=0x1F6D2 | 0x1F6D5..=0x1F6D9 | 0x1F6DC..=0x1F6DF
            | 0x1F6EB..=0x1F6EC | 0x1F6F4..=0x1F6FC | 0x1F7E0..=0x1F7EB | 0x1F7F0 | 0x1F90C..=0x1F93A | 0x1F93C..=0x1F945
            | 0x1F947..=0x1F9AF | 0x1F9B4..=0x1F9FF | 0x1FA70..=0x1FA7C | 0x1FA80..=0x1FAC6 | 0x1FAC8 | 0x1FACC..=0x1FADD
            | 0x1FADF..=0x1FAEB | 0x1FAEF..=0x1FAFA
    )
}

/// Shown as text unless U+FE0F follows, such as U+2122 (trade mark) and U+1F5A5 (a computer).
#[rustfmt::skip]
fn text_by_default(c: char) -> bool {
    matches!(
        u32::from(c),
        0xA9
            | 0xAE | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x2194..=0x2199 | 0x21A9..=0x21AA | 0x2328 | 0x23CF | 0x23ED..=0x23EF
            | 0x23F1..=0x23F2 | 0x23F8..=0x23FA | 0x24C2 | 0x25AA..=0x25AB | 0x25B6 | 0x25C0 | 0x25FB..=0x25FC | 0x2600..=0x2604 | 0x260E
            | 0x2611 | 0x2618 | 0x261D | 0x2620 | 0x2622..=0x2623 | 0x2626 | 0x262A | 0x262E..=0x262F | 0x2638..=0x263A | 0x2640 | 0x2642
            | 0x265F..=0x2660 | 0x2663 | 0x2665..=0x2666 | 0x2668 | 0x267B | 0x267E | 0x2692 | 0x2694..=0x2697 | 0x2699 | 0x269B..=0x269C
            | 0x26A0 | 0x26A7 | 0x26B0..=0x26B1 | 0x26C8 | 0x26CF | 0x26D1 | 0x26D3 | 0x26E9 | 0x26F0..=0x26F1 | 0x26F4 | 0x26F7..=0x26F9
            | 0x2702 | 0x2708..=0x2709 | 0x270C..=0x270D | 0x270F | 0x2712 | 0x2714 | 0x2716 | 0x271D | 0x2721 | 0x2733..=0x2734 | 0x2744
            | 0x2747 | 0x2763..=0x2764 | 0x27A1 | 0x2934..=0x2935 | 0x2B05..=0x2B07 | 0x3030 | 0x303D | 0x3297 | 0x3299 | 0x1F170..=0x1F171
            | 0x1F17E..=0x1F17F | 0x1F202 | 0x1F237 | 0x1F321 | 0x1F324..=0x1F32C | 0x1F336 | 0x1F37D | 0x1F396..=0x1F397
            | 0x1F399..=0x1F39B | 0x1F39E..=0x1F39F | 0x1F3CB..=0x1F3CE | 0x1F3D4..=0x1F3DF | 0x1F3F3 | 0x1F3F5 | 0x1F3F7 | 0x1F43F
            | 0x1F441 | 0x1F4FD | 0x1F549..=0x1F54A | 0x1F56F..=0x1F570 | 0x1F573..=0x1F579 | 0x1F587 | 0x1F58A..=0x1F58D | 0x1F590
            | 0x1F5A5 | 0x1F5A8 | 0x1F5B1..=0x1F5B2 | 0x1F5BC | 0x1F5C2..=0x1F5C4 | 0x1F5D1..=0x1F5D3 | 0x1F5DC..=0x1F5DE | 0x1F5E1
            | 0x1F5E3 | 0x1F5E8 | 0x1F5EF | 0x1F5F3 | 0x1F5FA | 0x1F6CB | 0x1F6CD..=0x1F6CF | 0x1F6E0..=0x1F6E5 | 0x1F6E9 | 0x1F6F0
            | 0x1F6F3
    )
}

fn is_regional(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

/// Can text with `c` hold an emoji? A cheap first look: most text has none of these characters. A
/// sign that is text by default is an emoji only beside one of them.
pub fn may_be_emoji(c: char) -> bool {
    !c.is_ascii() && (matches!(c, '\u{FE0F}' | '\u{20E3}') || is_regional(c) || emoji_by_default(c))
}

/// Is the grapheme cluster `s` an emoji (UTS #51)? U+FE0E asks for the text form.
pub fn is_emoji_cluster(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else { return false };
    if s.contains('\u{FE0E}') {
        return false;
    }
    if is_regional(first) {
        return chars.next().is_some_and(is_regional);
    }
    if matches!(first, '0'..='9' | '#' | '*') {
        return s.contains('\u{20E3}');
    }
    emoji_by_default(first) || text_by_default(first) && chars.any(|c| c == '\u{FE0F}' || emoji_by_default(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_emoji_are_emoji() {
        let alone = ["\u{1F600}", "\u{2B50}", "\u{2764}\u{FE0F}", "\u{1F5A5}\u{FE0F}", "\u{1F336}\u{FE0F}"];
        let flag_and_keycaps = ["\u{1F1EC}\u{1F1E7}", "1\u{FE0F}\u{20E3}", "#\u{20E3}"];
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        let (tone, on_fire) = ("\u{270C}\u{1F3FD}", "\u{2764}\u{200D}\u{1F525}");
        for s in alone.into_iter().chain(flag_and_keycaps).chain([family, tone, on_fire]) {
            assert!(is_emoji_cluster(s), "{s:?}");
            assert!(s.chars().any(may_be_emoji), "the first look passes {s:?} by");
        }
    }

    /// Unicode shows these as text, and so does the page, as before there was a colour font.
    #[test]
    fn text_signs_stay_text_without_the_emoji_sign() {
        let signs = ["\u{2122}", "\u{A9}", "\u{2714}", "\u{2605}", "\u{2665}", "\u{2194}", "\u{1F5A5}", "\u{1F336}"];
        for s in signs.into_iter().chain(["1", "#", "a", "e\u{0301}", "\u{1F1EC}", "\u{FE0F}", "1\u{FE0F}", ""]) {
            assert!(!is_emoji_cluster(s), "{s:?}");
        }
        assert!(!is_emoji_cluster("\u{1F600}\u{FE0E}"), "the text form is asked for");
    }

    #[test]
    fn the_tables_do_not_overlap_and_hold_no_plain_letters() {
        let all = || (0u32..0x1FFFF).filter_map(char::from_u32);
        let both: Vec<char> = all().filter(|c| emoji_by_default(*c) && text_by_default(*c)).collect();
        assert!(both.is_empty(), "{both:?}");
        assert!(!all().take(0x80).any(|c| emoji_by_default(c) || text_by_default(c)));
        assert_eq!((all().filter(|c| emoji_by_default(*c)).count(), all().filter(|c| text_by_default(*c)).count()), (1198, 207));
    }
}
