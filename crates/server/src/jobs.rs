//! Background translation jobs.
//!
//! [`JobManager`] owns one broadcast channel + cancellation token per live
//! job, spawns [`PageEngine::translate_book_with_progress`], mirrors
//! progress into the DB job row, and emits the terminal job event.
//! Finished jobs resolve their state from the DB, so `get`/`subscribe`
//! keep working (with an immediate terminal event) after a restart.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use futures::{Stream, StreamExt};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_util::sync::CancellationToken;
use translate_jap_core::{now_unix, Job, JobEvent, JobStatus};

use crate::pipeline::{BatchProgress, PageEngine, PageOptions};
use crate::store::{JobUpdate, Store};
use crate::{Error, Result};

/// Capacity of each per-job broadcast channel.
const CHANNEL_CAPACITY: usize = 256;

/// Stream of job events returned by [`JobManager::subscribe`].
pub type JobEventStream = Pin<Box<dyn Stream<Item = JobEvent> + Send>>;

#[derive(Default)]
struct Inner {
    senders: Mutex<HashMap<String, broadcast::Sender<JobEvent>>>,
    cancels: Mutex<HashMap<String, CancellationToken>>,
}

/// Manages background translation jobs. Cheap to clone.
#[derive(Clone)]
pub struct JobManager {
    store: Store,
    engine: PageEngine,
    inner: Arc<Inner>,
}

impl std::fmt::Debug for JobManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JobManager").finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Clamp an inclusive 0-based page range into `[0, page_count - 1]`.
/// Returns `(from, to)`; for an empty book both are 0.
pub fn clamp_range(page_count: usize, from: Option<i32>, to: Option<i32>) -> (i32, i32) {
    if page_count == 0 {
        return (0, 0);
    }
    let max = page_count as i32 - 1;
    let mut lo = from.unwrap_or(0).clamp(0, max);
    let mut hi = to.unwrap_or(max).clamp(0, max);
    if lo > hi {
        std::mem::swap(&mut lo, &mut hi);
    }
    (lo, hi)
}

impl JobManager {
    /// Create a manager bound to a store and engine.
    pub fn new(store: Store, engine: PageEngine) -> Self {
        Self {
            store,
            engine,
            inner: Arc::new(Inner::default()),
        }
    }

    /// Store used by this manager.
    pub fn store(&self) -> &Store {
        &self.store
    }

    /// Start translating pages `from_idx..=to_idx` (0-based, clamped) of a
    /// book in the background and return the created [`Job`] row.
    pub fn start_translate(
        &self,
        book_id: &str,
        from_idx: i32,
        to_idx: i32,
        force: bool,
    ) -> Result<Job> {
        let _book = self.store.get_book(book_id)?;
        let pages = self.store.list_pages(book_id)?;
        let (from_clamped, to_clamped) = clamp_range(pages.len(), Some(from_idx), Some(to_idx));
        let total = pages
            .iter()
            .filter(|p| p.idx >= from_clamped && p.idx <= to_clamped)
            .count();
        let job = self
            .store
            .create_job(book_id, from_clamped, to_clamped, total)?;
        let job_id = job.id.clone();

        let (sender, _rx) = broadcast::channel(CHANNEL_CAPACITY);
        let cancel = CancellationToken::new();
        lock(&self.inner.senders).insert(job_id.clone(), sender.clone());
        lock(&self.inner.cancels).insert(job_id.clone(), cancel.clone());

        let engine = self.engine.clone();
        let store = self.store.clone();
        let inner = self.inner.clone();
        let book_id_owned = book_id.to_string();
        tokio::spawn(async move {
            let started = Instant::now();
            let _ = store.update_job(
                &job_id,
                &JobUpdate {
                    status: Some(JobStatus::Running),
                    total: Some(total),
                    ..Default::default()
                },
            );
            let _ = sender.send(JobEvent::JobStarted {
                job_id: job_id.clone(),
                total,
            });

            let progress_store = store.clone();
            let progress_job_id = job_id.clone();
            let progress: crate::pipeline::ProgressCallback = Arc::new(move |p: &BatchProgress| {
                let _ = progress_store.update_job_progress(
                    &progress_job_id,
                    p.done,
                    p.failed,
                    p.current_page,
                );
            });

            let opts = PageOptions {
                force,
                skip_inpaint: false,
            };
            let result = engine
                .translate_book_with_progress(
                    &book_id_owned,
                    from_clamped,
                    to_clamped,
                    &opts,
                    &cancel,
                    Some(sender.clone()),
                    Some(progress),
                )
                .await;

            let finished_at = now_unix();
            let elapsed_ms = started.elapsed().as_millis() as u64;
            match result {
                Ok(summary) if summary.cancelled || cancel.is_cancelled() => {
                    let _ = store.update_job(
                        &job_id,
                        &JobUpdate {
                            status: Some(JobStatus::Cancelled),
                            done: Some(summary.done),
                            failed: Some(summary.failed),
                            current_page: Some(None),
                            finished_at: Some(Some(finished_at)),
                            ..Default::default()
                        },
                    );
                    let _ = sender.send(JobEvent::JobCancelled {
                        job_id: job_id.clone(),
                    });
                }
                Ok(summary) => {
                    let _ = store.update_job(
                        &job_id,
                        &JobUpdate {
                            status: Some(JobStatus::Done),
                            done: Some(summary.done),
                            failed: Some(summary.failed),
                            current_page: Some(None),
                            finished_at: Some(Some(finished_at)),
                            ..Default::default()
                        },
                    );
                    let _ = sender.send(JobEvent::JobDone {
                        job_id: job_id.clone(),
                        done: summary.done,
                        failed: summary.failed,
                        ms: elapsed_ms,
                    });
                }
                Err(e) if cancel.is_cancelled() || matches!(e, Error::Cancelled) => {
                    let _ = store.update_job(
                        &job_id,
                        &JobUpdate {
                            status: Some(JobStatus::Cancelled),
                            current_page: Some(None),
                            finished_at: Some(Some(finished_at)),
                            ..Default::default()
                        },
                    );
                    let _ = sender.send(JobEvent::JobCancelled {
                        job_id: job_id.clone(),
                    });
                }
                Err(e) => {
                    let msg = e.to_string();
                    let _ = store.update_job(
                        &job_id,
                        &JobUpdate {
                            status: Some(JobStatus::Failed),
                            current_page: Some(None),
                            error: Some(Some(msg.clone())),
                            finished_at: Some(Some(finished_at)),
                            ..Default::default()
                        },
                    );
                    let _ = sender.send(JobEvent::JobFailed {
                        job_id: job_id.clone(),
                        error: msg,
                    });
                }
            }
            lock(&inner.cancels).remove(&job_id);
            lock(&inner.senders).remove(&job_id);
        });

        Ok(job)
    }

    /// Subscribe to a job's event stream.
    ///
    /// Already-finished jobs (in DB) yield exactly one terminal event and
    /// then end; live jobs stream from the broadcast channel until the
    /// terminal event.
    pub fn subscribe(&self, job_id: &str) -> Result<JobEventStream> {
        let job = self.store.get_job(job_id)?;
        let terminal = terminal_event(&job);
        if let Some(event) = terminal {
            return Ok(Box::pin(futures::stream::once(async move { event })));
        }
        let sender = lock(&self.inner.senders).get(job_id).cloned();
        match sender {
            Some(sender) => {
                let rx = sender.subscribe();
                let stream = BroadcastStream::new(rx).filter_map(|res| match res {
                    Ok(event) => futures::future::ready(Some(event)),
                    Err(tokio_stream::wrappers::errors::BroadcastStreamRecvError::Lagged(_)) => {
                        futures::future::ready(None)
                    }
                });
                Ok(Box::pin(stream))
            }
            None => {
                // Non-terminal in DB but no live task (e.g. server restart):
                // report it as failed rather than hanging forever.
                let event = JobEvent::JobFailed {
                    job_id: job_id.to_string(),
                    error: "job was interrupted by a server restart".to_string(),
                };
                Ok(Box::pin(futures::stream::once(async move { event })))
            }
        }
    }

    /// Cancel a live job. Returns `true` when a running task was signalled.
    pub fn cancel(&self, job_id: &str) -> Result<bool> {
        let job = self.store.get_job(job_id)?;
        if job.status.is_terminal() {
            return Ok(false);
        }
        if let Some(token) = lock(&self.inner.cancels).get(job_id).cloned() {
            token.cancel();
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Cancel every live job (server shutdown).
    pub fn cancel_all(&self) {
        let tokens: Vec<CancellationToken> = lock(&self.inner.cancels).values().cloned().collect();
        for token in tokens {
            token.cancel();
        }
    }

    /// Fetch a job (DB is the source of truth, so this also works for jobs
    /// created before a server restart).
    pub fn get(&self, job_id: &str) -> Result<Job> {
        self.store.get_job(job_id)
    }
}

fn terminal_event(job: &Job) -> Option<JobEvent> {
    let ms = match (job.finished_at, job.created_at) {
        (Some(f), c) if f >= c => ((f - c) * 1000) as u64,
        _ => 0,
    };
    match job.status {
        JobStatus::Done => Some(JobEvent::JobDone {
            job_id: job.id.clone(),
            done: job.done,
            failed: job.failed,
            ms,
        }),
        JobStatus::Failed => Some(JobEvent::JobFailed {
            job_id: job.id.clone(),
            error: job
                .error
                .clone()
                .unwrap_or_else(|| "job failed".to_string()),
        }),
        JobStatus::Cancelled => Some(JobEvent::JobCancelled {
            job_id: job.id.clone(),
        }),
        JobStatus::Queued | JobStatus::Running => None,
    }
}

trait TerminalStatus {
    fn is_terminal(&self) -> bool;
}

impl TerminalStatus for JobStatus {
    fn is_terminal(&self) -> bool {
        matches!(
            self,
            JobStatus::Done | JobStatus::Failed | JobStatus::Cancelled
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_range_cases() {
        assert_eq!(clamp_range(0, None, None), (0, 0));
        assert_eq!(clamp_range(5, None, None), (0, 4));
        assert_eq!(clamp_range(5, Some(-3), Some(99)), (0, 4));
        assert_eq!(clamp_range(5, Some(3), Some(1)), (1, 3));
        assert_eq!(clamp_range(5, Some(2), None), (2, 4));
    }

    #[test]
    fn terminal_event_from_done_job() {
        let job = Job {
            id: "j1".into(),
            book_id: "b1".into(),
            from_idx: 0,
            to_idx: 2,
            status: JobStatus::Done,
            created_at: 100,
            total: 3,
            done: 2,
            failed: 1,
            current_page: None,
            error: None,
            finished_at: Some(105),
        };
        match terminal_event(&job) {
            Some(JobEvent::JobDone {
                done, failed, ms, ..
            }) => {
                assert_eq!(done, 2);
                assert_eq!(failed, 1);
                assert_eq!(ms, 5000);
            }
            other => panic!("expected JobDone, got {other:?}"),
        }
    }

    fn deferred_manager(store: Store) -> JobManager {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("tj-jobs-{}-{nanos}", std::process::id()));
        let cfg = translate_jap_core::AppConfig {
            data_dir: root.join("data"),
            models_dir: root.join("data/models"),
            ollama_base_url: "http://127.0.0.1:1".to_string(),
            ..translate_jap_core::AppConfig::default()
        };
        let engine = crate::pipeline::PageEngine::load_deferred(cfg, store.clone()).unwrap();
        JobManager::new(store, engine)
    }

    #[tokio::test]
    async fn subscribe_finished_db_job_emits_terminal_once() {
        let store = Store::open_in_memory().unwrap();
        let book = store.create_book("T", None).unwrap();
        let job = store.create_job(&book.id, 0, 0, 1).unwrap();
        store
            .update_job(
                &job.id,
                &JobUpdate {
                    status: Some(JobStatus::Cancelled),
                    finished_at: Some(Some(1)),
                    ..Default::default()
                },
            )
            .unwrap();
        let manager = deferred_manager(store);
        let mut stream = manager.subscribe(&job.id).unwrap();
        let first = stream.next().await.expect("terminal event");
        assert!(
            matches!(first, JobEvent::JobCancelled { .. }),
            "got: {first:?}"
        );
        assert!(stream.next().await.is_none(), "stream ends after terminal");
    }

    #[tokio::test]
    async fn subscribe_and_cancel_missing_or_finished_job() {
        let store = Store::open_in_memory().unwrap();
        let book = store.create_book("T", None).unwrap();
        let job = store.create_job(&book.id, 0, 0, 1).unwrap();
        store
            .update_job(
                &job.id,
                &JobUpdate {
                    status: Some(JobStatus::Done),
                    done: Some(1),
                    finished_at: Some(Some(2)),
                    ..Default::default()
                },
            )
            .unwrap();
        let manager = deferred_manager(store);

        assert!(manager.subscribe("no-such-job").is_err());
        assert!(matches!(
            manager.cancel("no-such-job"),
            Err(crate::Error::NotFound(_))
        ));
        assert_eq!(
            manager.cancel(&job.id).unwrap(),
            false,
            "finished job: no-op"
        );

        let mut stream = manager.subscribe(&job.id).unwrap();
        match stream.next().await {
            Some(JobEvent::JobDone { done, failed, .. }) => {
                assert_eq!((done, failed), (1, 0));
            }
            other => panic!("expected JobDone from DB, got {other:?}"),
        }
    }

    #[test]
    fn start_translate_missing_book_is_not_found() {
        let store = Store::open_in_memory().unwrap();
        let manager = deferred_manager(store);
        assert!(matches!(
            manager.start_translate("no-such-book", 0, 0, false),
            Err(crate::Error::NotFound(_))
        ));
    }

    #[test]
    fn cancel_all_no_running_jobs() {
        let store = Store::open_in_memory().unwrap();
        let manager = deferred_manager(store);
        // cancel_all should be a no-op when no jobs are running
        manager.cancel_all();
        // Should not panic
        let _ = manager.get("any-job-id").err();
    }

    #[tokio::test]
    async fn cancel_live_job_emits_job_cancelled_event() {
        let store = Store::open_in_memory().unwrap();
        let book = store.create_book("T", None).unwrap();
        store
            .insert_page_parts(&book.id, 0, "0.png", 10, 10)
            .unwrap();
        let manager = deferred_manager(store);
        let job = manager.start_translate(&book.id, 0, 0, false).unwrap();
        // Subscribe to the live job before cancelling so the broadcast
        // stream contains the task's events.
        let mut stream = manager.subscribe(&job.id).unwrap();
        assert!(
            manager.cancel(&job.id).unwrap(),
            "live job cancel must signal"
        );
        let mut saw_cancelled = false;
        loop {
            let outcome = tokio::time::timeout(std::time::Duration::from_secs(5), stream.next())
                .await
                .expect("stream must yield events");
            let event = match outcome {
                Some(event) => event,
                None => break,
            };
            if matches!(event, JobEvent::JobCancelled { .. }) {
                saw_cancelled = true;
                break;
            }
        }
        assert!(saw_cancelled, "live job stream must contain JobCancelled");
        // The DB row reaches the cancelled status.
        let j = manager.get(&job.id).unwrap();
        assert!(
            matches!(j.status, JobStatus::Cancelled),
            "status: {:?}",
            j.status
        );
    }
}
