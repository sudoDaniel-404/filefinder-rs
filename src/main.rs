//! ff (File Finder) - a fast, multithreaded file/directory name finder.
//!
//! Walks a directory tree with a small pool of worker threads and reports
//! every file/directory whose name (or full path, with `-p`) matches a
//! pattern - a regex by default, or a glob with `-g`. Written from scratch:
//! its own directory walker (with real multithreading, not just
//! `std::fs` in a loop), its own glob-to-regex translator, and its own
//! matching/filtering, with `regex` as the only external dependency (for
//! the regex engine itself - writing one from scratch wasn't the point of
//! this exercise).

mod cli;
mod exec;
mod glob;
mod matcher;
mod walk;

use std::io::{self, Write};
use std::process::ExitCode;
use std::sync::mpsc;

use cli::ParseOutcome;
use matcher::{EntryKind, Matcher};
use walk::{walk, Found, WalkOptions};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match cli::parse(args) {
        ParseOutcome::Exit(code) => return code,
        ParseOutcome::Run(opts) => opts,
    };

    let matcher = match Matcher::build(&opts) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("ff: {e}");
            return ExitCode::FAILURE;
        }
    };

    let (tx, rx) = mpsc::channel::<Found>();
    let walk_opts = WalkOptions {
        threads: opts.threads,
        max_depth: opts.max_depth,
    };

    let root = opts.root.clone();
    let absolute = opts.absolute;
    let print0 = opts.print0;
    let exec_template = opts.exec.clone();

    // The walker's worker threads run inside `walk()` (via `thread::scope`,
    // so it only returns once they've all finished); meanwhile this thread
    // drains the channel and prints/executes as results arrive, so results
    // can appear before the whole tree has been scanned. Running the walk
    // on its own thread lets us do both at once without the channel ever
    // filling up and blocking a worker.
    let walk_thread = std::thread::spawn(move || {
        walk(root, &matcher, &walk_opts, tx);
    });

    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut found_any = false;

    for found in rx {
        found_any = true;
        let display_path = if absolute {
            std::env::current_dir()
                .map(|cwd| cwd.join(&found.path))
                .unwrap_or_else(|_| found.path.clone())
        } else {
            found.path.clone()
        };

        if let Some(template) = &exec_template {
            let _ = out.flush();
            exec::run(template, &display_path);
            continue;
        }

        let suffix = match found.kind {
            EntryKind::Dir => "/",
            _ => "",
        };
        if print0 {
            let _ = write!(out, "{}{}\0", display_path.display(), suffix);
        } else {
            let _ = writeln!(out, "{}{}", display_path.display(), suffix);
        }
    }

    let _ = out.flush();
    walk_thread.join().expect("walker thread panicked");

    if found_any {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
