//! What PDFs and prints are made from (StarDocs card 648): a copy of the document without its open
//! suggestions ([`Session::for_output`]). The document on the page is only read.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use wordcraft_engine::layout::DocLayout;
use wordcraft_engine::{Selection, Session};

use crate::WordApp;

/// All that the Print page's copy depends on.
#[derive(Clone, PartialEq)]
struct Of {
    document: u64,
    rev: u64,
    selection: Selection,
    page: usize,
    markup: bool,
    colour: bool,
    fields: bool,
}

/// The copy that the Print page shows, counts and prints.
#[derive(Clone)]
pub(crate) struct Printed {
    pub copy: Rc<Session>,
    pub layout: Arc<DocLayout>,
    /// No two have the same: what is drawn of one is kept under it.
    pub number: u64,
}

/// It is kept until something it depends on changes, and so is an error: it is not tried again in every frame.
pub(crate) struct Kept {
    of: Of,
    made: Result<Printed, String>,
}

impl WordApp {
    /// The copy that command `id` makes its PDF from. Print's own follows the choices of its page.
    pub fn output(&mut self, id: &str) -> Result<Rc<Session>, String> {
        if let Some(held) = &self.held_output {
            return Ok(held.clone());
        }
        if matches!(id, "ui.print" | "ui.printSubmit" | "file.printPdf") { self.printed().map(|p| p.copy) } else { self.copy_for(false) }
    }

    /// The copy the Print page is about, with its layout.
    pub(crate) fn printed(&mut self) -> Result<Printed, String> {
        static NUMBER: AtomicU64 = AtomicU64::new(0);
        let s = &self.session;
        let of = Of {
            document: s.document_id(),
            rev: s.rev(),
            selection: s.sel.clone(),
            page: s.page_hint,
            markup: s.prefs.print_markup,
            colour: self.ui.print_backgrounds,
            fields: self.ui.update_fields_before_print,
        };
        if let Some(p) = &self.printed
            && p.of == of
        {
            return p.made.clone();
        }
        let made = self.copy_for(true).map(|copy| {
            let layout = copy.export_layout_with(of.markup);
            Printed { copy, layout, number: NUMBER.fetch_add(1, Ordering::Relaxed) }
        });
        self.printed = Some(Kept { of, made: made.clone() });
        made
    }

    fn copy_for(&self, print: bool) -> Result<Rc<Session>, String> {
        let mut copy = self.session.for_output(print && self.ui.update_fields_before_print).map_err(|error| {
            log::error!("a copy to print from: {error}");
            let why = if self.session.doc.revisions.is_empty() {
                "The fields couldn't be brought up to date, so there is no PDF."
            } else {
                "The open suggestions couldn't be left out, so there is no PDF. Accept or reject them, then try again."
            };
            tl!(why).to_owned()
        })?;
        // Comments hidden beside the page are printed all the same when that is asked for.
        copy.prefs.markup.comments = true;
        if print && !self.ui.print_backgrounds {
            copy.doc.settings.page_color = None;
            copy.doc.settings.page_picture = None;
        }
        Ok(Rc::new(copy))
    }
}
