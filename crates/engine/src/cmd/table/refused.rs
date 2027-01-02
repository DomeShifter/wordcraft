//! Table changes while suggesting (StarDocs card 497). Word keeps no mark for a column that came
//! or went, for merged or split cells, or for a column's width, so such a change would be made at
//! once, for everybody, and Reject couldn't take it back. It is refused instead. Rows, a whole
//! table and words have marks; looks and row heights change at once, as in Word.

use std::collections::BTreeSet;

use super::cells::{cell, selected_cells};
use super::structure::cols_to_delete;
use crate::cmd::{table_draw, table_mouse, table_resize};
use crate::{Session, p};
use serde_json::Value;

/// Why such a change is refused, in the words the person reads.
pub const NOT_A_SUGGESTION: &str = "This table change can't be a suggestion. Switch to Editing to make it.";

/// Whether the command `id` with `v` is refused now because changes are tracked. For front ends,
/// which would otherwise open a dialog or start a drag for it.
pub fn refused_while_suggesting(s: &mut Session, id: &str, v: &Value) -> bool {
    let suggesting = s.doc.settings.track_changes || s.doc.settings.protection.as_deref() == Some("trackedChanges");
    suggesting && id.starts_with("table.") && s.why_disabled(id).is_none() && not_a_suggestion(s, id, v)
}

/// Whether `id` with `v` changes a table in a way no tracked change can hold. What the command
/// would refuse for a reason of its own (nothing to merge, no border there) is `false`: it says so.
pub(crate) fn not_a_suggestion(s: &mut Session, id: &str, v: &Value) -> bool {
    match id {
        "table.insertColumnLeft"
        | "table.insertColumnRight"
        | "table.sort"
        | "table.toText"
        | "table.fromText"
        | "table.split"
        | "table.columnWidth"
        | "table.distributeColumns" => true,
        "table.autofit" => p::str(v, "mode") != Some("fixed"),
        "table.splitTable" => cell(s).is_ok_and(|(_, r, _)| r > 0),
        "table.merge" => selected_cells(s).len() > 1,
        "table.deleteColumn" => some_columns_go(s).is_some(),
        "table.deleteCells" => cell_goes(s),
        // `cellWidth: null` takes a cell's width away, which is a change of it too.
        "table.properties" => p::f32(v, "columnWidth").is_some() || v.get("cellWidth").is_some(),
        "table.insertAt" => table_mouse::inserts_column(s, v),
        "table.fitColumn" => table_mouse::fits_column(s, v),
        "table.resizeDrag" => table_resize::moves_columns(s, v),
        "table.draw" => table_draw::draws_line(s, v),
        "table.eraser" => table_draw::erases_line(s, v),
        _ => false,
    }
}

/// The columns Delete Columns takes when the table stays.
fn some_columns_go(s: &Session) -> Option<BTreeSet<usize>> {
    let (tp, r, c) = cell(s).ok()?;
    cols_to_delete(s, &tp, r, c)
}

/// Whether Delete Cells takes cells out of a row that stays.
fn cell_goes(s: &Session) -> bool {
    cell(s).is_ok_and(|(tp, r, c)| {
        let row = s.doc.table(s.sel.focus.story, &tp).and_then(|t| t.rows.get(r));
        row.is_some_and(|row| row.cells.len() > 1 && c < row.cells.len())
    })
}
