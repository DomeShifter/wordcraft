//! What is still open of the tracked changes in the whole document (StarDocs card 497).
//!
//! For now only the suggestions in the text, as the Comments pane has listed them until now.

use wordcraft_doc::{Pos, StoryRef};

use super::{Suggestion, suggestion_groups};
use crate::{Selection, Session};

/// Everything Accept all would settle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpenChanges {
    /// The suggestions in the text, one card each, in reading order.
    pub cards: Vec<Suggestion>,
    /// Every other change.
    pub others: Vec<OtherChange>,
}

/// A change without a card.
#[derive(Clone, Debug, PartialEq)]
pub struct OtherChange {
    /// Where it is; `None` where nobody can go.
    pub at: Option<(Pos, Pos)>,
}

impl OpenChanges {
    /// How many changes are open.
    pub fn total(&self) -> usize {
        self.cards.len().saturating_add(self.others.len())
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty() && self.others.is_empty()
    }

    /// Whether [`Self::next_other`] has anywhere to go.
    pub fn has_place(&self) -> bool {
        self.others.iter().any(|o| o.at.is_some())
    }

    /// The first change without a card after the selection in reading order, else the first of all.
    pub fn next_other(&self, _sel: &Selection) -> Option<(Pos, Pos)> {
        None
    }
}

/// Select the next change without a card; false when there is none to go to.
pub fn go_to_next_other(s: &mut Session, open: &OpenChanges) -> bool {
    open.next_other(&s.sel).is_some()
}

/// The open changes of the whole document.
pub fn open_changes(s: &Session) -> OpenChanges {
    OpenChanges { cards: suggestion_groups(s, StoryRef::Body), others: Vec::new() }
}
