//! The open changes that have a card of their own, with a tick and a cross (StarDocs card 497):
//! suggested words, and formatting of the text itself (0088).
//!
//! What is one formatting card: touching letters that the same person formatted the same way,
//! whatever the time between, with the paragraph marks among them, across the same person's own new
//! words and across letters that had those settings already; and, apart from the letters, the
//! formatting of paragraphs that follow each other. The same way means the same settings with the
//! same values, so what the card says is true of all of it.
//!
//! So one command can still give more cards: Clear formatting gives one for each part that had
//! settings, beside one for the paragraphs, and the alignment of a table cell one for its paragraphs
//! beside the change of the cell. And bold that is taken off again leaves a card: the letters say "not
//! bold" then, which is not the same as nothing where a style is bold.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wordcraft_doc::{Document, Path, Pos};

use super::Suggestion;
use super::open_changes::{OpenChanges, OtherChange, Part, What};
use super::suggestions::holds;

/// Formatting somebody suggested for letters, or for whole paragraphs, of the body.
#[derive(Clone, Debug, PartialEq)]
pub struct FormatChange {
    pub start: Pos,
    pub end: Pos,
    pub author: String,
    /// Of its newest revision.
    pub date: String,
    /// The settings it changed: `{"prop", "value"}` each, a `null` value for one taken away.
    pub props: Vec<Value>,
    /// Formatting of whole paragraphs, not of letters.
    pub paragraph: bool,
    /// What Accept and Reject settle.
    pub(super) change: OtherChange,
}

impl FormatChange {
    /// Whether the letter at `pos` (the one before it with `before`), the paragraph mark there
    /// (`mark`) or its paragraph is part of this change.
    fn holds(&self, pos: &Pos, before: bool, mark: bool) -> bool {
        let What::Marks(spots) = &self.change.what else { return false };
        let letter = if before { pos.off.checked_sub(1) } else { Some(pos.off) };
        spots.iter().filter(|x| x.story == pos.story && x.path == pos.path).any(|x| match x.part {
            Part::Letters(from, to) => letter.is_some_and(|c| from <= c && c < to),
            Part::Mark => mark,
            _ => true,
        })
    }

    fn revs(&self) -> BTreeSet<u32> {
        let What::Marks(spots) = &self.change.what else { return BTreeSet::new() };
        spots.iter().map(|x| x.rev).collect()
    }
}

/// What a card is about; in one place the words come first and the paragraph last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CardKind {
    Words,
    Letters,
    Paragraph,
}

/// Which card it is: what it is about, where, of which revisions, and what it says. Undo and a new
/// change can give the same place and the same revision number to something else.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardId {
    pub kind: CardKind,
    pub start: Pos,
    pub end: Pos,
    pub revs: BTreeSet<u32>,
    pub says: Vec<Value>,
}

/// One card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Card<'a> {
    Words(&'a Suggestion),
    Format(&'a FormatChange),
}

impl<'a> Card<'a> {
    pub fn kind(self) -> CardKind {
        match self {
            Card::Words(_) => CardKind::Words,
            Card::Format(f) if f.paragraph => CardKind::Paragraph,
            Card::Format(_) => CardKind::Letters,
        }
    }

    pub fn start(self) -> &'a Pos {
        match self {
            Card::Words(g) => &g.start,
            Card::Format(f) => &f.start,
        }
    }

    pub fn end(self) -> &'a Pos {
        match self {
            Card::Words(g) => &g.end,
            Card::Format(f) => &f.end,
        }
    }

    pub fn author(self) -> &'a str {
        match self {
            Card::Words(g) => &g.author,
            Card::Format(f) => &f.author,
        }
    }

    pub fn date(self) -> &'a str {
        match self {
            Card::Words(g) => &g.date,
            Card::Format(f) => &f.date,
        }
    }

    /// What `review.accept` and `review.reject` take as `card`.
    pub fn id(self) -> CardId {
        let (revs, says) = match self {
            Card::Words(g) => (g.pieces.iter().flat_map(|p| [p.ins, p.del]).flatten().collect(), vec![json!(g.old), json!(g.new)]),
            Card::Format(f) => (f.revs(), f.props.clone()),
        };
        CardId { kind: self.kind(), start: self.start().clone(), end: self.end().clone(), revs, says }
    }

    /// Before which card this one comes in the text.
    fn order(self) -> (&'a Path, usize, CardKind) {
        (&self.start().path, self.start().off, self.kind())
    }
}

impl OpenChanges {
    /// The cards of the body in reading order.
    pub fn in_order(&self) -> Vec<Card<'_>> {
        let mut all: Vec<Card<'_>> = self.cards.iter().map(Card::Words).chain(self.formats.iter().map(Card::Format)).collect();
        all.sort_by(|a, b| a.order().cmp(&b.order()));
        all
    }

    /// Every card a click can open: words outside the body have one beside the page too.
    fn all_cards(&self) -> impl Iterator<Item = Card<'_>> {
        let outside = self.others.iter().filter_map(|o| if let What::Words(g) = &o.what { Some(&**g) } else { None });
        self.cards.iter().chain(outside).map(Card::Words).chain(self.formats.iter().map(Card::Format))
    }

    /// The card `id` names; `None` when that change is no longer open, or is not the same any more.
    pub fn card(&self, id: &CardId) -> Option<Card<'_>> {
        self.all_cards().find(|c| c.kind() == id.kind && *c.start() == id.start && c.id() == *id)
    }

    /// The card for the letter at `pos` of `doc` (the one before it with `before`), of `kind` when
    /// given: its words, else its formatting, else that of its paragraph.
    pub fn card_at(&self, doc: &Document, pos: &Pos, before: bool, kind: Option<CardKind>) -> Option<Card<'_>> {
        // As for suggested words: a click past the last letter is on the mark.
        let mark = !before && doc.para(pos.story, &pos.path).is_some_and(|p| p.len() == pos.off);
        let here = |c: &Card<'_>| match c {
            Card::Words(g) => holds(g, pos, before),
            Card::Format(f) => f.holds(pos, before, mark),
        };
        self.all_cards().filter(|c| kind.is_none_or(|k| k == c.kind()) && here(c)).min_by_key(|c| c.kind())
    }
}
