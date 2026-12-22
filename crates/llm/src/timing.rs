//! Per-turn numeric diagnostics. No task inheritance or process-wide buffer.
use serde::Serialize;
use std::{cell::RefCell, future::Future, time::Instant};

tokio::task_local! {
    static TRACE: RefCell<Trace>;
}

/// One request or local operation. Timings of nested operations overlap.
#[derive(Default, Serialize)]
pub struct Trace {
    samples: Vec<Sample>,
    dropped: usize,
}

#[derive(Default, Serialize)]
struct Sample {
    stage: &'static str,
    elapsed_ms: u128,
    #[serde(skip_serializing_if = "Option::is_none")]
    headers_ms: Option<u128>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    http_statuses: Vec<u16>,
    retries: u32,
    backoff_ms: u128,
    input_tokens: Option<u32>,
    output_tokens: Option<u32>,
    status: &'static str,
}

/// Collect only the work polled inside this future, including cancelled requests.
pub async fn capture<T>(work: impl Future<Output = T>) -> (T, Trace) {
    TRACE
        .scope(RefCell::default(), async move {
            let result = work.await;
            (result, TRACE.with(|slot| slot.take()))
        })
        .await
}

/// Use only fixed internal stage names. A dropped operation records cancellation.
pub struct Timer {
    started: Instant,
    waiting_since: Option<Instant>,
    sample: Sample,
}

impl Timer {
    pub fn start(stage: &'static str) -> Self {
        Self {
            started: Instant::now(),
            waiting_since: None,
            sample: Sample {
                stage,
                status: "cancelled",
                ..Sample::default()
            },
        }
    }

    pub(crate) fn headers(&mut self, status: u16) {
        // One request plus up to four retries. Never retain the body or header values.
        if self.sample.http_statuses.len() < 5 {
            self.sample.http_statuses.push(status);
        }
        self.sample.headers_ms = Some(self.started.elapsed().as_millis());
    }

    pub(crate) async fn backoff(&mut self, delay: std::time::Duration) {
        self.waiting_since = Some(Instant::now());
        tokio::time::sleep(delay).await;
        self.end_wait();
        self.sample.retries += 1;
    }

    fn end_wait(&mut self) {
        if let Some(start) = self.waiting_since.take() {
            self.sample.backoff_ms += start.elapsed().as_millis();
        }
    }

    pub(crate) fn usage(&mut self, input: u32, output: u32) {
        self.sample.input_tokens = Some(input);
        self.sample.output_tokens = Some(output);
    }

    pub fn finish(mut self, status: &'static str) {
        self.sample.status = status;
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.end_wait();
        let mut sample = std::mem::take(&mut self.sample);
        sample.elapsed_ms = self.started.elapsed().as_millis();
        tracing::debug!(target: "paper_graph::latency", stage = sample.stage,
            status = sample.status, elapsed_ms = %sample.elapsed_ms, headers_ms = ?sample.headers_ms,
            http_statuses = ?sample.http_statuses, retries = sample.retries, backoff_ms = %sample.backoff_ms,
            input_tokens = sample.input_tokens, output_tokens = sample.output_tokens, "QA timing");
        let _ = TRACE.try_with(|slot| {
            let mut trace = slot.borrow_mut();
            if trace.samples.len() < 256 {
                trace.samples.push(sample);
            } else {
                trace.dropped = trace.dropped.saturating_add(1);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn interleaved_turns_keep_only_their_own_samples() {
        let (a, b) = tokio::join!(
            capture(async {
                let t = Timer::start("read");
                tokio::task::yield_now().await;
                t.finish("ok");
            }),
            capture(async {
                let _cancelled = Timer::start("review");
            })
        );
        assert_eq!(a.1.samples.len(), 1);
        assert_eq!(a.1.samples[0].stage, "read");
        assert_eq!(b.1.samples.len(), 1);
        assert_eq!(b.1.samples[0].status, "cancelled");
    }

    #[tokio::test]
    async fn interrupted_backoff_reports_wait_without_counting_an_unsent_retry() {
        use std::time::Duration;
        let (_, trace) = capture(async {
            let mut timer = Timer::start("query");
            timer.waiting_since = Some(Instant::now() - Duration::from_millis(20));
        })
        .await;
        let sample = &trace.samples[0];
        assert_eq!(sample.status, "cancelled");
        assert_eq!(sample.retries, 0);
        assert!(sample.backoff_ms >= 20);
    }

    #[tokio::test]
    async fn captures_http_statuses_without_response_content() {
        let (_, trace) = capture(async {
            let mut timer = Timer::start("vision_read");
            for status in [429, 503, 503, 502, 200] {
                timer.headers(status);
            }
            timer.finish("ok");
        })
        .await;
        assert_eq!(trace.samples[0].http_statuses, [429, 503, 503, 502, 200]);
    }

    #[tokio::test]
    async fn tracing_has_a_fixed_memory_bound() {
        let (_, trace) = capture(async {
            for _ in 0..300 {
                Timer::start("grep").finish("ok");
            }
        })
        .await;
        assert_eq!(trace.samples.len(), 256);
        assert_eq!(trace.dropped, 44);
    }
}
