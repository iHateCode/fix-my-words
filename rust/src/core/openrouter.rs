#![allow(unused, dead_code)]
//! Stub. Piece 1 writes this file and removes the line above.

use crate::core::endpoint::Server;
use crate::types::*;

pub struct OpenRouter {}

impl OpenRouter {
    pub fn new(server: &Server) -> OpenRouter {
        todo!()
    }
}

impl Ai for OpenRouter {
    async fn fix(&self, ask: Ask<'_>, on_piece: &mut dyn FnMut(&str)) -> Result<(), AiError> {
        todo!()
    }
}
