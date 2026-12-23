//! Compiled-in shared prompts, error table, and default models.

use crate::types::{Model, Models};

const SYSTEM_PROMPT_RAW: &str = include_str!("../../../shared/system-prompt.txt");
pub(crate) const ERRORS_JSON: &str = include_str!("../../../shared/errors.json");

/// System prompt from `shared/system-prompt.txt` with Windows line endings normalised to `\n`.
pub fn system_prompt() -> String {
    SYSTEM_PROMPT_RAW.replace("\r\n", "\n")
}

/// Default primary and backup models, matching `OpenRouterClient.swift`.
pub fn models() -> Models {
    Models {
        primary: Model {
            id: "openai/gpt-6-luna".to_string(),
            effort: Some("none".to_string()),
        },
        backup: Model {
            id: "google/gemini-3.8-flash".to_string(),
            effort: Some("low".to_string()),
        },
    }
}
