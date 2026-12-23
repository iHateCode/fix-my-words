//! Compiled-in shared prompts, command instructions, error table, and default models.

use serde::Deserialize;

use crate::types::{Model, Models};

const SYSTEM_PROMPT_RAW: &str = include_str!("../../../shared/system-prompt.txt");
const COMMANDS_JSON: &str = include_str!("../../../shared/commands.json");
pub(crate) const ERRORS_JSON: &str = include_str!("../../../shared/errors.json");

#[derive(Deserialize)]
struct CommandsFile {
    commands: Vec<CommandEntry>,
}

#[derive(Deserialize)]
struct CommandEntry {
    instruction: String,
    #[serde(rename = "builtInID")]
    built_in_id: Option<String>,
}

/// System prompt from `shared/system-prompt.txt` with Windows line endings normalised to `\n`.
pub fn system_prompt() -> String {
    SYSTEM_PROMPT_RAW.replace("\r\n", "\n")
}

/// Instruction for the built-in Proofread command from `shared/commands.json`.
pub fn proofread_instruction() -> String {
    let parsed: CommandsFile =
        serde_json::from_str(COMMANDS_JSON).expect("commands.json is not valid JSON");
    parsed
        .commands
        .into_iter()
        .find(|c| c.built_in_id.as_deref() == Some("proofread"))
        .expect("commands.json has no proofread command")
        .instruction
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
