use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use fix_my_words_poc::types::*;

#[derive(Clone, Default)]
pub struct FakeAi(Arc<Mutex<AiState>>);

#[derive(Default)]
pub struct AiState {
    /// One per request, in order. A request with none left fails the test.
    pub replies: VecDeque<Reply>,
    /// The requests made. One without a key is not a request.
    pub requests: Vec<Request>,
}

pub struct Reply {
    pub pieces: Vec<String>,
    /// `None`: the answer never ends, so the test can cancel it.
    pub end: Option<Result<(), AiError>>,
}

pub struct Request {
    pub key: ApiKey,
    pub text: String,
    pub instruction: String,
    pub model: Model,
}

impl FakeAi {
    pub fn state(&self) -> MutexGuard<'_, AiState> {
        self.0.lock().unwrap()
    }

    /// Takes `&str` or `String` pieces. For an answer with none, write `&[""; 0]`.
    pub fn reply(&self, pieces: &[impl AsRef<str>], end: Option<Result<(), AiError>>) {
        let pieces = pieces.iter().map(|piece| piece.as_ref().into()).collect();
        self.state().replies.push_back(Reply { pieces, end });
    }
}

impl Ai for FakeAi {
    async fn fix(&self, ask: Ask<'_>, on_piece: &mut dyn FnMut(&str)) -> Result<(), AiError> {
        let Some(key) = ask.key else {
            return Err(AiError::NoKey);
        };
        let reply = {
            let mut state = self.state();
            state.requests.push(Request {
                key: key.clone(),
                text: ask.text.to_string(),
                instruction: ask.instruction.to_string(),
                model: ask.model.clone(),
            });
            state.replies.pop_front().expect("no reply left")
        };
        for piece in reply.pieces {
            on_piece(&piece);
            tokio::task::yield_now().await;
        }
        match reply.end {
            Some(end) => end,
            None => std::future::pending().await,
        }
    }
}
