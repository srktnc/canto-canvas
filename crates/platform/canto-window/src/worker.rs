//! Optional rendering worker for a host that owns presentation.
//! All UI state stays on one worker thread. A full queue returns the request
//! so the host can coalesce input instead of blocking the event loop.
use std::{
    sync::mpsc::{self, Receiver, SyncSender, TrySendError},
    thread::{self, JoinHandle},
};

type Job<T, R> = (T, mpsc::Sender<R>);
pub struct RenderWorker<T, R> {
    jobs: Option<SyncSender<Job<T, R>>>,
    thread: Option<JoinHandle<()>>,
}
impl<T: Send + 'static, R: Send + 'static> RenderWorker<T, R> {
    /// Construct the renderer inside the worker. Its state need not be Send.
    pub fn spawn<F: FnMut(T) -> R + 'static>(
        init: impl FnOnce() -> F + Send + 'static,
    ) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel::<Job<T, R>>(1);
        let thread = thread::Builder::new()
            .name("canto-render".into())
            .spawn(move || {
                let mut draw = init();
                for (frame, reply) in rx {
                    let _ = reply.send(draw(frame));
                }
            })?;
        Ok(Self {
            jobs: Some(tx),
            thread: Some(thread),
        })
    }
    /// The reply signals CPU submission. GPU completion belongs to the host.
    pub fn submit(&self, frame: T) -> Result<Receiver<R>, TrySendError<T>> {
        let (tx, rx) = mpsc::channel();
        self.jobs
            .as_ref()
            .unwrap()
            .try_send((frame, tx))
            .map_err(|err| match err {
                TrySendError::Full((f, _)) => TrySendError::Full(f),
                TrySendError::Disconnected((f, _)) => TrySendError::Disconnected(f),
            })?;
        Ok(rx)
    }
}
impl<T, R> Drop for RenderWorker<T, R> {
    fn drop(&mut self) {
        self.jobs.take();
        if let Some(worker) = self.thread.take()
            && worker.thread().id() != thread::current().id()
        {
            let _ = worker.join();
        }
    }
}
#[test]
fn bounded_queue_preserves_order_and_joins() {
    let (tx, rx) = mpsc::channel();
    let (ready, started) = mpsc::channel();
    let worker = RenderWorker::spawn(move || {
        let count = std::cell::Cell::new(0);
        move |i| {
            if i == 1 {
                ready.send(()).unwrap();
                rx.recv().unwrap();
            }
            count.set(count.get() + i);
            count.get()
        }
    })
    .unwrap();
    let a = worker.submit(1).unwrap();
    started.recv().unwrap();
    let b = worker.submit(2).unwrap();
    let busy = worker.submit(3);
    tx.send(()).unwrap();
    drop(worker);
    assert!(matches!(busy, Err(TrySendError::Full(3))));
    assert_eq!((a.recv().unwrap(), b.recv().unwrap()), (1, 3));
}

/// UI-side mailbox with at most one submitted frame and one pending snapshot.
/// Call poll on the event loop until idle. Only unsent snapshots may be replaced.
pub struct LatestFrame<T, R> {
    worker: RenderWorker<T, R>,
    pending: Option<T>,
    reply: Option<Receiver<R>>,
}
impl<T: Send + 'static, R: Send + 'static> LatestFrame<T, R> {
    pub fn spawn<F: FnMut(T) -> R + 'static>(
        init: impl FnOnce() -> F + Send + 'static,
    ) -> std::io::Result<Self> {
        Ok(Self {
            worker: RenderWorker::spawn(init)?,
            pending: None,
            reply: None,
        })
    }
    /// Return the obsolete unsent snapshot to its owner for buffer reuse.
    pub fn replace(&mut self, frame: T) -> Option<T> {
        self.pending.replace(frame)
    }
    pub fn idle(&self) -> bool {
        self.reply.is_none() && self.pending.is_none()
    }
    pub fn poll(&mut self) -> Result<Option<R>, mpsc::RecvError> {
        let result = if let Some(reply) = &self.reply {
            match reply.try_recv() {
                Ok(v) => {
                    self.reply = None;
                    Some(v)
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(None),
                Err(mpsc::TryRecvError::Disconnected) => return Err(mpsc::RecvError),
            }
        } else {
            None
        };
        if let Some(frame) = self.pending.take() {
            self.reply = Some(self.worker.submit(frame).map_err(|_| mpsc::RecvError)?);
        }
        Ok(result)
    }
}

#[test]
fn newest_snapshot_wins() {
    let mut worker = LatestFrame::spawn(|| |i| i).unwrap();
    worker.replace(1);
    assert_eq!(worker.poll().unwrap(), None);
    worker.replace(2);
    assert_eq!(worker.replace(3), Some(2));
    let mut out = vec![];
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !worker.idle() {
        assert!(std::time::Instant::now() < limit);
        out.extend(worker.poll().unwrap());
        std::thread::yield_now();
    }
    assert_eq!(out, [1, 3]);
}
