#![allow(unused, dead_code)]
//! Stub. Piece 1 writes this file and removes the line above.

pub enum Server {
    OpenRouter,
    Test(reqwest::Url),
}
pub const OVERRIDE_ALLOWED: bool = cfg!(debug_assertions);
pub const STUB_KEY: &str = "sk-or-stub";
pub fn server(value: Option<&str>, override_allowed: bool) -> Server {
    todo!()
}
