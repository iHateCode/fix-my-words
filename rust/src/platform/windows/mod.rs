#![allow(unused, dead_code)]
//! Stub. Piece 3 writes this file and removes the line above.

mod clipboard;
mod keys;
mod text;
mod window;

pub use window::*;

use super::Desktop;

/// Called once, on the worker thread.
pub fn desktop() -> Box<dyn Desktop> {
    todo!()
}
