//! Runs one proofreading session with quiet-retry and backup-model fallback rules.

use std::time::Instant;

use crate::core::{diff, failure, prompt};
use crate::log::{self, Safe, step};
use crate::types::{Ai, AiError, Ask, FixJob, PanelState};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Stop,
    Backup,
    Retry,
}

fn next_action(error: &AiError) -> Next {
    match error {
        AiError::NoKey | AiError::Unauthorized | AiError::OutOfCredit => Next::Stop,
        AiError::BadRequest(_) | AiError::Blocked(_) | AiError::TimedOut => Next::Backup,
        AiError::RateLimited
        | AiError::Server(_)
        | AiError::Network
        | AiError::EmptyAnswer
        | AiError::Incomplete
        | AiError::BadResponse => Next::Retry,
    }
}

fn kind(error: &AiError) -> (&'static str, i64) {
    match error {
        AiError::NoKey => ("no_key", 1),
        AiError::Unauthorized => ("unauthorized", 1),
        AiError::OutOfCredit => ("out_of_credit", 1),
        AiError::BadRequest(_) => ("bad_request", 1),
        AiError::Blocked(_) => ("blocked", 1),
        AiError::RateLimited => ("rate_limited", 1),
        AiError::Server(code) => ("server", i64::from(*code)),
        AiError::TimedOut => ("timed_out", 1),
        AiError::Network => ("network", 1),
        AiError::EmptyAnswer => ("empty_answer", 1),
        AiError::Incomplete => ("incomplete", 1),
        AiError::BadResponse => ("bad_response", 1),
    }
}

/// The thinking level as a fixed name. The saved one is a free text, so it is never printed itself.
fn thinking(level: Option<&str>) -> (&'static str, i64) {
    let name = match level {
        None => "thinking_not_sent",
        Some("max") => "thinking_max",
        Some("xhigh") => "thinking_xhigh",
        Some("high") => "thinking_high",
        Some("medium") => "thinking_medium",
        Some("low") => "thinking_low",
        Some("minimal") => "thinking_minimal",
        Some("none") => "thinking_off",
        Some(_) => "thinking_custom",
    };
    (name, 1)
}

/// Runs one fix to its end. `on_partial` gets the whole answer so far, and "" when an attempt starts.
/// Returns `Review`, `NoChanges` or `Failed`, never another state. Dropping the future cancels it.
pub async fn run(ai: &impl Ai, job: &FixJob, on_partial: &mut dyn FnMut(&str)) -> PanelState {
    let edges = prompt::split_edges(&job.selection);
    let mut model = &job.models.primary;
    let mut using_backup = false;
    let mut retried_primary = !job.quiet_retry;

    loop {
        on_partial("");
        let mut answer = String::new();
        let ask = Ask {
            key: job.key.as_ref(),
            text: &edges.core,
            instruction: &job.instruction,
            model,
        };
        log::event_with(
            step::REQUEST,
            &[("model", Safe::model(&model.id))],
            &[
                thinking(model.effort.as_deref()),
                ("chars", edges.core.chars().count() as i64),
                ("backup", i64::from(using_backup)),
            ],
        );
        let sent = Instant::now();
        let elapsed = || ("ms", sent.elapsed().as_millis() as i64);
        let outcome = ai
            .fix(ask, &mut |piece| {
                if answer.is_empty() {
                    log::event(step::FIRST_TEXT, &[elapsed()]);
                }
                answer.push_str(piece);
                on_partial(&answer);
            })
            .await;
        match &outcome {
            Ok(()) => log::event(step::END, &[elapsed()]),
            // The kind only: a server's words can quote the text.
            Err(error) => log::event(step::FAILURE, &[kind(error), elapsed()]),
        }

        match outcome {
            Ok(()) => {
                let fixed = prompt::clean_if_safe(&answer, &edges.core);
                if fixed == edges.core {
                    return PanelState::NoChanges;
                }
                let result = format!("{}{}{}", edges.lead, fixed, edges.trail);
                let spans = if diff::character_count(&edges.core) > diff::MAX_HIGHLIGHT_LENGTH {
                    Vec::new()
                } else {
                    diff::spans(&edges.core, &fixed)
                };
                return PanelState::Review {
                    result,
                    diff: spans,
                    used_backup: using_backup,
                };
            }
            Err(error) => {
                let next = next_action(&error);
                if !using_backup && next == Next::Retry && !retried_primary {
                    retried_primary = true;
                } else if !using_backup
                    && next != Next::Stop
                    && job.models.backup != job.models.primary
                {
                    model = &job.models.backup;
                    using_backup = true;
                } else {
                    return PanelState::Failed(failure::from_ai(&error));
                }

                if !job.retry_pause.is_zero() {
                    tokio::time::sleep(job.retry_pause).await;
                }
            }
        }
    }
}
