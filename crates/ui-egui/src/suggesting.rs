//! What can't be a suggestion is refused by the session (StarDocs card 497,
//! `wordcraft_engine::cmd::refused`). Here it is asked before anything opens or starts to move: a
//! window, the file picker, crop mode, a drag.

use serde_json::{Value, json};
use wordcraft_engine::cmd::{objects, refused};

use crate::WordApp;

impl WordApp {
    /// Why `id` with `params` is refused while changes are suggested, told on the status line too.
    /// For a command of this front end it asks about the change that it leads to.
    pub fn not_a_suggestion(&mut self, id: &str, params: &Value) -> Option<&'static str> {
        let why = match leads_to(self, id, params) {
            Some(change) => refused::why_not_a_suggestion(&mut self.session, change, &json!({})),
            None => refused::why_not_a_suggestion(&mut self.session, id, params),
        }?;
        // A drag on a ruler asked that its steps become one: there are none to join now.
        self.session.forget_undo_join();
        self.status(why);
        Some(why)
    }
}

/// The change behind a command that only opens something.
fn leads_to(app: &WordApp, id: &str, params: &Value) -> Option<&'static str> {
    Some(match id {
        // Leaving crop mode changes nothing.
        "ui.crop" if crate::crop::active(app).is_none() => "picture.crop",
        "ui.changePicture" => "picture.change",
        "view.altTextPane" => {
            let opens = params.get("value").and_then(Value::as_bool).unwrap_or(!app.session.view.alt_text_pane);
            if !opens || objects::selected(&app.session).is_none() {
                return None;
            }
            "object.altText"
        }
        "ui.dialog" => match params.get("name").and_then(Value::as_str)? {
            "pageSetup" => "layout.pageSetup",
            "columns" => "layout.columns",
            "lineNumbers" => "layout.lineNumbers",
            "hyphenation" | "manualHyphenation" => "layout.hyphenation",
            "pageNumbers" => "layout.pageNumberFormat",
            "pageBorders" => "design.pageBorders",
            "watermark" => "design.watermark",
            "pictureSize" => "picture.size",
            _ => return None,
        },
        _ => return None,
    })
}
