//! Concurrent directory walker.
//!
//! Multiple worker threads pull directories off a shared queue, `read_dir`
//! them, and push any subdirectories they find back onto the queue - a
//! simple work-stealing breadth-first search. Results are streamed back to
//! the caller over a channel as they're found, so the first matches can
//! print before the whole tree has even been scanned.
//!
//! # Termination detection
//!
//! The tricky part of "N threads pulling from a shared queue" is knowing
//! *when everyone is done* - an empty queue doesn't mean "finished", it
//! might just mean every other thread is mid-`read_dir` and about to push
//! more work. This uses the standard fix: a `pending` counter (how many
//! directories are queued OR currently being processed) that lives in the
//! *same* mutex as the queue itself, so "queue is empty and pending is
//! zero" can be checked as a single atomic step. A directory is counted in
//! `pending` from the moment it's pushed until the thread that popped it
//! has finished `read_dir`-ing it (see `push` / `finish_one` below) - so if
//! `pending` is ever observed to be `0` while holding the lock, there is
//! provably no outstanding work anywhere, not even "about to be queued".

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Condvar, Mutex};

use crate::matcher::{EntryKind, Matcher};

struct WorkItem {
    path: PathBuf,
    depth: usize,
}

struct State {
    queue: VecDeque<WorkItem>,
    pending: usize,
}

struct Shared {
    state: Mutex<State>,
    cond: Condvar,
}

impl Shared {
    fn pop(&self) -> Option<WorkItem> {
        let mut st = self.state.lock().unwrap();
        loop {
            if let Some(item) = st.queue.pop_front() {
                return Some(item);
            }
            if st.pending == 0 {
                return None; // genuinely nothing left, anywhere
            }
            st = self.cond.wait(st).unwrap();
        }
    }

    /// Queue a newly-discovered directory. Must increment `pending` before
    /// any other thread can observe the queue as empty-and-settled.
    fn push(&self, item: WorkItem) {
        let mut st = self.state.lock().unwrap();
        st.pending += 1;
        st.queue.push_back(item);
        self.cond.notify_all();
    }

    /// Mark one previously-popped directory as fully processed.
    fn finish_one(&self) {
        let mut st = self.state.lock().unwrap();
        st.pending -= 1;
        if st.pending == 0 {
            self.cond.notify_all(); // wake any workers waiting to confirm we're done
        }
    }
}

pub struct WalkOptions {
    pub threads: usize,
    pub max_depth: Option<usize>,
}

/// A found entry, sent to the collector as soon as a worker matches it.
pub struct Found {
    pub path: PathBuf,
    pub kind: EntryKind,
}

pub fn walk(root: PathBuf, matcher: &Matcher, opts: &WalkOptions, tx: Sender<Found>) {
    let shared = Shared {
        state: Mutex::new(State {
            queue: VecDeque::from([WorkItem {
                path: root,
                depth: 0,
            }]),
            pending: 1,
        }),
        cond: Condvar::new(),
    };

    std::thread::scope(|scope| {
        for _ in 0..opts.threads.max(1) {
            let shared = &shared;
            let tx = tx.clone();
            scope.spawn(move || worker_loop(shared, matcher, opts, &tx));
        }
    });
}

fn worker_loop(shared: &Shared, matcher: &Matcher, opts: &WalkOptions, tx: &Sender<Found>) {
    while let Some(item) = shared.pop() {
        process_dir(item, shared, matcher, opts, tx);
        shared.finish_one();
    }
}

fn process_dir(
    item: WorkItem,
    shared: &Shared,
    matcher: &Matcher,
    opts: &WalkOptions,
    tx: &Sender<Found>,
) {
    let entries = match fs::read_dir(&item.path) {
        Ok(rd) => rd,
        Err(_) => return, // permission denied, race (deleted mid-walk), etc. - skip quietly
    };

    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if matcher.is_pruned(&path) {
            continue;
        }

        let meta = match entry.metadata() {
            // `metadata()` on a DirEntry does NOT follow symlinks on most
            // platforms' std implementations the way `fs::metadata` does -
            // it reports the symlink itself, which is exactly what we want:
            // a symlink is reported as a symlink, and we never recurse
            // through it (avoids symlink loops).
            Ok(m) => m,
            Err(_) => continue,
        };

        let kind = if meta.file_type().is_symlink() {
            EntryKind::Symlink
        } else if meta.is_dir() {
            EntryKind::Dir
        } else {
            EntryKind::File
        };

        if matcher.is_match(&path, &kind) {
            let _ = tx.send(Found {
                path: path.clone(),
                kind,
            });
        }

        if matches!(kind, EntryKind::Dir) {
            let within_depth = opts.max_depth.map(|d| item.depth + 1 < d).unwrap_or(true);
            if within_depth {
                shared.push(WorkItem {
                    path,
                    depth: item.depth + 1,
                });
            }
        }
    }
}
