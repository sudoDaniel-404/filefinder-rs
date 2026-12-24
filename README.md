# ff (File Finder)

Published at [github.com/sudoDaniel-404/filefinder-rs](https://github.com/sudoDaniel-404/filefinder-rs).

A fast, **multithreaded** file/directory name finder, written from scratch in
Rust - in the spirit of tools like `fd` or Windows' Everything: tell it a
name pattern, it walks the tree with a small pool of worker threads and
streams back every match as soon as it's found.

### Features

* **Multithreaded directory walk** - a work-stealing queue shared by N
  worker threads (default: your CPU's available parallelism), with results
  streamed back as they're found rather than collected and printed at the end.
* **Regex by default**, or a **glob** (`-g`, supports `*`, `?`, `[abc]`,
  `[!abc]`) if you'd rather write `*.rs` than `\.rs$`.
* **Smart case** - case-insensitive unless your pattern has an uppercase
  letter (or you force it with `-s`/`-i`).
* Match just the **filename** (default) or the **full path** (`-p`).
* Hidden files/directories are **skipped by default** (`-H` to include them).
* Filter by **type** (`-t f/d/l`), **extension** (`-e`), or **exclude**
  paths containing a substring (`-E`).
* **`-x/--exec`** to run a command per result (`{}` is replaced with the path) -
  same idea as `find -exec` / `fd -x`.

### Usage

```
Usage: ff [options] [pattern] [path]

  -g, --glob                 Treat pattern as a glob instead of regex
  -p, --full-path             Match the full path instead of just the file name
  -s, --case-sensitive        Force case-sensitive search
  -i, --ignore-case           Force case-insensitive search
  -H, --hidden                Include hidden files/directories
  -t, --type <f|d|l>           Only show this type (repeatable)
  -e, --extension <ext>       Only show files with this extension (repeatable)
  -E, --exclude <pattern>     Exclude paths containing this substring (repeatable)
  -d, --max-depth <n>         Only descend n directory levels
  -a, --absolute-path         Print absolute paths
  -0, --print0                NUL-separated output (for xargs -0)
  -j, --threads <n>           Number of worker threads
  -x, --exec <cmd> ...        Run <cmd> per result, "{}" -> path
  -V, --version / -h, --help
```

```bash
ff                        # list everything under .
ff config                 # files/dirs whose name contains "config"
ff -g '*.rs' src/          # glob, searched under src/
ff -t f -e rs 'test_'      # only .rs files whose name contains "test_"
ff -H -t f secret          # include dotfiles too
ff -0 '\.log$' | xargs -0 rm   # delete every .log file found
ff -x wc -l {} -e rs        # run `wc -l <path>` for every .rs file found
```

### How the concurrency works

Worker threads pull directories off a shared queue (`src/walk.rs`), read
each one, push any subdirectories back onto the queue, and send matches
down a channel to the main thread, which prints them as they arrive. The
one genuinely tricky part of "N threads sharing a work queue" is knowing
*when everyone is actually done* - an empty queue doesn't mean finished,
it might just mean every other thread is mid-`read_dir` and about to push
more work. This uses a `pending` counter living in the *same* lock as the
queue (incremented when a directory is queued, decremented once it's been
fully read), so "queue empty AND pending == 0" can be checked as a single
atomic step with no window for a false "done". See the doc-comment at the
top of `src/walk.rs` for the full reasoning, and
`cargo test` for a correctness check plus repeated multithreaded-vs-single-threaded
comparisons.

### Installation

```bash
cargo install --path .
# binary is called `ff`
```

### Project layout

```
src/
├── main.rs      - wiring: parse args, build matcher, walk, print/exec results
├── cli.rs       - argument parsing
├── glob.rs      - glob -> regex translation (+ unit tests)
├── matcher.rs   - regex/type/extension/exclude filtering (+ unit tests)
├── walk.rs      - the multithreaded directory walker
└── exec.rs      - -x/--exec command execution
```

### License

MIT.
