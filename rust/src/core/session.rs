#![allow(unused, dead_code)]
//! Stub. Piece 1 writes this file and removes the line above.

use crate::types::*;

/// Runs one fix to its end. `on_partial` gets the whole answer so far, and "" when an attempt starts.
/// Returns `Review`, `NoChanges` or `Failed`, never another state. Dropping the future cancels it.
pub async fn run(ai: &impl Ai, job: &FixJob, on_partial: &mut dyn FnMut(&str)) -> PanelState {
    todo!()
}
