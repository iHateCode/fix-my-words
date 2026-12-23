//! Runs one proofreading session with quiet-retry and backup-model fallback rules.

use crate::core::{diff, failure, prompt};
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
        let outcome = ai
            .fix(ask, &mut |piece| {
                answer.push_str(piece);
                on_partial(&answer);
            })
            .await;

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
