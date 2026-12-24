//! Core proofreading logic: shared prompts, cleanup, word diff, OpenRouter client, and retry session.

pub mod catalogue;
pub mod commands;
pub mod diff;
pub mod document;
pub mod endpoint;
pub mod failure;
pub mod history;
pub mod openrouter;
pub mod preferences;
pub mod prompt;
pub mod resources;
pub mod session;
pub mod shortcut;
