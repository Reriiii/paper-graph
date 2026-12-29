//! Process-local reservations for optional free chat providers.
use super::{ChatModel, Duration, Instant, ModelError, Value};
use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

pub(super) const GROQ_OUTPUT: usize = 1024;

#[derive(Default)]
pub(super) struct Quotas(Mutex<HashMap<&'static str, Window>>);

#[derive(Default)]
struct Window {
    calls: Vec<(Instant, usize)>,
    until: Option<Instant>,
}

impl Quotas {
    pub(super) fn reserve(&self, model: &str, body: &Value) -> Result<(), ModelError> {
        let choice = ChatModel::from_id(model).ok_or_else(super::invalid)?;
        let (minute, day, tokens) = match choice {
            // Reserve the entire output allowance and estimate input from serialized bytes.
            ChatModel::Groq => (10, 100, body.to_string().len().div_ceil(3) + GROQ_OUTPUT),
            ChatModel::GlmFree => (20, 50, 0),
            ChatModel::Gemini => (5, 50, 0),
            _ => return Err(ModelError::MissingApiKey),
        };
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(choice.id())
            .or_default()
            .reserve(Instant::now(), minute, day, tokens)
    }

    pub(super) fn pause(&self, model: &str, wait: Option<Duration>) {
        if let Some(choice) = ChatModel::from_id(model) {
            let mut map = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            let window = map.entry(choice.id()).or_default();
            let delay = wait
                .unwrap_or(Duration::from_secs(60))
                .clamp(Duration::from_secs(1), Duration::from_secs(86400));
            window.until = window.until.max(Some(Instant::now() + delay));
        }
    }
}

impl Window {
    fn reserve(
        &mut self,
        now: Instant,
        minute: usize,
        day: usize,
        tokens: usize,
    ) -> Result<(), ModelError> {
        let limited = |wait| ModelError::RateLimited {
            retry_after: Some(wait),
        };
        if let Some(until) = self.until.filter(|end| *end > now) {
            return Err(limited(until - now));
        }
        self.calls
            .retain(|(at, _)| now.duration_since(*at).as_secs() < 86400);
        for (seconds, requests, allowance) in [(86400, day, 200_000), (60, minute, 8_000)] {
            let span = Duration::from_secs(seconds);
            let mut total = tokens;
            for (index, (at, count)) in self
                .calls
                .iter()
                .rev()
                .take_while(|(at, _)| now.duration_since(*at) < span)
                .enumerate()
            {
                total += count;
                if index + 1 >= requests || total > allowance {
                    return Err(limited(span - now.duration_since(*at)));
                }
            }
            if tokens > allowance {
                return Err(ModelError::Unavailable {
                    reason: "Shorten the prompt for the free token limit.".into(),
                });
            }
        }
        self.calls.push((now, tokens));
        Ok(())
    }
}

#[test]
fn quota_reservations_expire_and_count_tokens() -> Result<(), ModelError> {
    let now = Instant::now();
    let mut w = Window::default();
    w.reserve(now, 2, 2, 5000)?;
    assert!(w.reserve(now, 2, 2, 3001).is_err());
    w.reserve(now, 2, 2, 3000)?;
    assert!(w.reserve(now + Duration::from_secs(61), 2, 2, 1).is_err());
    w.reserve(now + Duration::from_secs(86400), 2, 2, 1)?;
    let q = Quotas::default();
    q.pause(ChatModel::Gemini.id(), None);
    assert!(q.reserve(ChatModel::Gemini.id(), &Value::Null).is_err());
    q.reserve(ChatModel::GlmFree.id(), &Value::Null)?;
    assert!(q.reserve(ChatModel::OpenRouter.id(), &Value::Null).is_err());
    Ok(())
}
