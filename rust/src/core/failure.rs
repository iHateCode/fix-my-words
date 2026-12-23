//! Maps AI and capture errors to user-facing messages and buttons from `shared/errors.json`.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::core::resources::ERRORS_JSON;
use crate::types::{AiError, Button, Failure};

#[derive(Deserialize)]
struct ErrorTable {
    errors: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    kind: String,
    message: Option<String>,
    #[serde(rename = "messageWithReason")]
    message_with_reason: Option<String>,
    action: Option<String>,
    #[serde(rename = "perSystem")]
    per_system: Option<HashMap<String, Outcome>>,
}

#[derive(Deserialize)]
struct Outcome {
    message: String,
    action: Option<String>,
}

#[cfg(target_os = "macos")]
const SYSTEM: &str = "mac";
#[cfg(target_os = "windows")]
const SYSTEM: &str = "windows";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM: &str = "mac";

fn table() -> &'static ErrorTable {
    static TABLE: OnceLock<ErrorTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(ERRORS_JSON).expect("errors.json is not a valid error table")
    })
}

fn parse_action(name: &str) -> Button {
    match name {
        "openSettings" => Button::OpenSettings,
        "openOpenRouter" => Button::OpenOpenRouter,
        "openSystemSettings" => Button::OpenSystemSettings,
        "retry" => Button::Retry,
        _ => panic!("errors.json contains an unknown action"),
    }
}

fn lookup(kind: &str, reason: &str) -> Failure {
    let row = table()
        .errors
        .iter()
        .find(|row| row.kind == kind)
        .expect("errors.json is missing an error row");

    if let Some(outcome) = row.per_system.as_ref().and_then(|map| map.get(SYSTEM)) {
        return Failure {
            message: outcome.message.clone(),
            button: outcome.action.as_deref().map(parse_action),
        };
    }

    let default_message = row
        .message
        .as_deref()
        .expect("errors.json row is missing a message");
    let message = if !reason.is_empty()
        && let Some(template) = row.message_with_reason.as_deref()
    {
        template.replace("{reason}", reason)
    } else {
        default_message.to_string()
    };

    Failure {
        message,
        button: row.action.as_deref().map(parse_action),
    }
}

pub fn from_ai(error: &AiError) -> Failure {
    match error {
        AiError::NoKey => lookup("noKey", ""),
        AiError::Unauthorized => lookup("unauthorized", ""),
        AiError::OutOfCredit => lookup("outOfCredit", ""),
        AiError::BadRequest(reason) | AiError::Blocked(reason) => lookup("refused", reason),
        AiError::RateLimited
        | AiError::Server(_)
        | AiError::Network
        | AiError::EmptyAnswer
        | AiError::Incomplete
        | AiError::BadResponse => lookup("noAnswer", ""),
        AiError::TimedOut => lookup("timedOut", ""),
    }
}

pub fn nothing_selected() -> Failure {
    lookup("nothingSelected", "")
}

pub fn no_access() -> Failure {
    lookup("noPermission", "")
}

pub fn other() -> Failure {
    lookup("other", "")
}
