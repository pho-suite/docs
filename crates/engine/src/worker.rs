//! Bounded single-owner session executor, for moving IPC off the UI thread.
//!
//! The same Session (and therefore the same bridge) is used for every operation. Tile
//! requests never interleave with another IPC request. This is the engine foundation;
//! UI scheduling, generation invalidation and event application remain the caller's job.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::thread::{self, JoinHandle};

use pho_docs_protocol::BridgeRequest;

use crate::{BridgeReply, EngineError, Session};

type Job = Box<dyn FnOnce(&mut Session) + Send + 'static>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerError {
    Busy,
    Stopped,
    Completed,
}

impl std::fmt::Display for WorkerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Busy => "document worker queue is busy",
            Self::Stopped => "document worker stopped",
            Self::Completed => "document worker result already consumed",
        })
    }
}

impl std::error::Error for WorkerError {}

// The lease is held by both the queued/running job and the result ticket. Abandoning a
// ticket does not allow overlapping paint work, and an unread result keeps the slot bounded.
struct PaintLease(Arc<AtomicBool>);

impl Drop for PaintLease {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub struct Pending<T> {
    receiver: Option<Receiver<T>>,
    lease: Option<Arc<PaintLease>>,
}

impl<T> Pending<T> {
    /// Poll without blocking. `Ok(None)` means the job is still queued or running.
    pub fn try_take(&mut self) -> Result<Option<T>, WorkerError> {
        let receiver = self.receiver.as_ref().ok_or(WorkerError::Completed)?;
        match receiver.try_recv() {
            Ok(value) => {
                self.receiver = None;
                self.lease = None;
                Ok(Some(value))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                self.lease = None;
                Err(WorkerError::Stopped)
            }
        }
    }
}

/// Caller-owned identity for a paint; generation changes when the document or viewport does.
/// Carrying it through completion lets the UI reject obsolete pixel results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaintRequest {
    pub generation: u64,
    pub width: u32,
    pub height: u32,
    pub x_twips: i32,
    pub y_twips: i32,
}

pub struct PendingPaint {
    pub request: PaintRequest,
    pending: Pending<Result<BridgeReply, EngineError>>,
}

impl PendingPaint {
    pub fn try_take(&mut self) -> Result<Option<Result<BridgeReply, EngineError>>, WorkerError> {
        self.pending.try_take()
    }
}

// Ensure cleanup also runs if a job panics. Dropping Session alone is not the normal close path.
struct SessionOwner(Session);

impl Drop for SessionOwner {
    fn drop(&mut self) {
        let _ = self.0.close();
    }
}

/// A single dedicated owner for one already-open document session.
///
/// At most one waiting job is queued in addition to the running job. Submissions never block;
/// paint has an additional one-outstanding-result limit. Drop closes the queue and joins the
/// owner, which waits for accepted jobs (and their existing bridge timeouts). Caller-supplied
/// operations must be bounded; UI teardown must arrange shutdown off its latency-critical path.
pub struct SessionWorker {
    sender: Option<SyncSender<Job>>,
    thread: Option<JoinHandle<()>>,
    paint_outstanding: Arc<AtomicBool>,
}

impl SessionWorker {
    pub fn start(session: Session) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Job>(1);
        let mut owner = SessionOwner(session);
        let thread = thread::Builder::new().name("pho-docs-session".into()).spawn(move || {
            while let Ok(job) = receiver.recv() {
                job(&mut owner.0);
            }
        })?;
        Ok(Self { sender: Some(sender), thread: Some(thread), paint_outstanding: Arc::new(AtomicBool::new(false)) })
    }

    /// Enqueue a session operation. The result is polled by the caller; the operation runs on
    /// the same owner thread as every paint. A full queue returns Busy without waiting. Dropping
    /// the result ticket does not cancel an already accepted operation.
    pub fn try_submit<T: Send + 'static>(&self, operation: impl FnOnce(&mut Session) -> T + Send + 'static) -> Result<Pending<T>, WorkerError> {
        self.submit(operation, None)
    }

    /// Enqueue a tile without waiting for LOK. Only one paint may be in flight or unread.
    pub fn try_paint(&self, request: PaintRequest) -> Result<PendingPaint, WorkerError> {
        self.paint_outstanding.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).map_err(|_| WorkerError::Busy)?;
        let lease = Arc::new(PaintLease(self.paint_outstanding.clone()));
        let pending = self.submit(
            move |session| {
                session.forward(BridgeRequest::PaintTile {
                    width: request.width,
                    height: request.height,
                    x_twips: request.x_twips,
                    y_twips: request.y_twips,
                })
            },
            Some(lease),
        )?;
        Ok(PendingPaint { request, pending })
    }

    fn submit<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut Session) -> T + Send + 'static,
        lease: Option<Arc<PaintLease>>,
    ) -> Result<Pending<T>, WorkerError> {
        let sender = self.sender.as_ref().ok_or(WorkerError::Stopped)?;
        let (reply, receiver) = mpsc::sync_channel(1);
        let job_lease = lease.clone();
        let job: Job = Box::new(move |session| {
            let _lease = job_lease;
            let value = operation(session);
            let _ = reply.send(value);
        });
        sender.try_send(job).map_err(|error| match error {
            TrySendError::Full(_) => WorkerError::Busy,
            TrySendError::Disconnected(_) => WorkerError::Stopped,
        })?;
        Ok(Pending { receiver: Some(receiver), lease })
    }
}

impl Drop for SessionWorker {
    fn drop(&mut self) {
        self.sender = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
