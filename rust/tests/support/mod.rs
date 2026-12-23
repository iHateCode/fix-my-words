//! Fakes for the traits. Each is a handle: clone it, give one away and look at the other.
//! A test file that leaves some of it unused brings it in with `#[allow(dead_code)] mod support;`.

pub mod ai;
pub mod desktop;
pub mod key_store;
pub mod library;
