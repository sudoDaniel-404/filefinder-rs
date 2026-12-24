//! Command-line argument parsing for `ff` (File Finder).

use std::path::PathBuf;
use std::process::ExitCode;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TypeFilter {
    File,
    Dir,
    Symlink,
}

pub struct Options {
    pub pattern: Option<String>,
    pub root: PathBuf,
    pub glob: bool,
    pub full_path: bool,
    pub sensitive: Option<bool>, // None = smart-case
    pub hidden: bool,
    pub types: Vec<TypeFilter>,
    pub extensions: Vec<String>,
    pub excludes: Vec<String>,
    pub max_depth: Option<usize>,
    pub absolute: bool,
    pub print0: bool,
    pub threads: usize,
    pub exec: Option<Vec<String>>,
}

pub enum ParseOutcome {
    Run(Options),
    Exit(ExitCode),
}

const USAGE: &str = r#"
  ff - fast file/directory name finder

  Usage: ff [options] [pattern] [path]

  If no pattern is given, every entry under <path> is listed.
  <path> defaults to the current directory.

  Options:
    -g, --glob                 Treat pattern as a glob (*, ?, [abc]) instead of regex
    -p, --full-path             Match the full path instead of just the file name
    -s, --case-sensitive        Force case-sensitive search
    -i, --ignore-case           Force case-insensitive search
    -H, --hidden                Include hidden files/directories (dotfiles) - excluded by default
    -t, --type <f|d|l>           Only show this type (repeatable): f=file, d=dir, l=symlink
    -e, --extension <ext>       Only show files with this extension (repeatable, no leading dot)
    -E, --exclude <pattern>     Exclude paths containing this substring/glob (repeatable)
    -d, --max-depth <n>         Only descend n directory levels
    -a, --absolute-path         Print absolute paths
    -0, --print0                Separate results with NUL instead of newline (for xargs -0)
    -j, --threads <n>           Number of worker threads (default: available parallelism)
    -x, --exec <cmd> ...        Execute <cmd> for each result; "{}" is replaced with the path.
                                 Consumes the rest of the command line.
    -V, --version                Output version
    -h, --help                   This message
"#;

pub fn parse(args: Vec<String>) -> ParseOutcome {
    let mut glob = false;
    let mut full_path = false;
    let mut sensitive: Option<bool> = None;
    let mut hidden = false;
    let mut types = Vec::new();
    let mut extensions = Vec::new();
    let mut excludes = Vec::new();
    let mut max_depth = None;
    let mut absolute = false;
    let mut print0 = false;
    let mut threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let mut exec: Option<Vec<String>> = None;
    let mut positionals: Vec<String> = Vec::new();

    let mut it = args.into_iter().peekable();
    while let Some(arg) = it.next() {
        if exec.is_some() {
            // handled below via -x branch (which consumes the rest itself);
            // unreachable in normal flow.
            break;
        }
        match arg.as_str() {
            "-V" | "--version" => {
                println!("{VERSION}");
                return ParseOutcome::Exit(ExitCode::SUCCESS);
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return ParseOutcome::Exit(ExitCode::SUCCESS);
            }
            "-g" | "--glob" => glob = true,
            "-p" | "--full-path" => full_path = true,
            "-s" | "--case-sensitive" => sensitive = Some(true),
            "-i" | "--ignore-case" => sensitive = Some(false),
            "-H" | "--hidden" => hidden = true,
            "-a" | "--absolute-path" => absolute = true,
            "-0" | "--print0" => print0 = true,
            "-t" | "--type" => match it.next().as_deref() {
                Some("f") | Some("file") => types.push(TypeFilter::File),
                Some("d") | Some("dir") | Some("directory") => types.push(TypeFilter::Dir),
                Some("l") | Some("symlink") => types.push(TypeFilter::Symlink),
                other => {
                    eprintln!(
                        "ff: --type expects f, d, or l (got {:?})",
                        other.unwrap_or("")
                    );
                    return ParseOutcome::Exit(ExitCode::FAILURE);
                }
            },
            "-e" | "--extension" => match it.next() {
                Some(ext) => extensions.push(ext.trim_start_matches('.').to_string()),
                None => return err_missing_arg(&arg),
            },
            "-E" | "--exclude" => match it.next() {
                Some(p) => excludes.push(p),
                None => return err_missing_arg(&arg),
            },
            "-d" | "--max-depth" => match it.next().and_then(|s| s.parse::<usize>().ok()) {
                Some(n) => max_depth = Some(n),
                None => {
                    eprintln!("ff: --max-depth expects a non-negative integer");
                    return ParseOutcome::Exit(ExitCode::FAILURE);
                }
            },
            "-j" | "--threads" => match it.next().and_then(|s| s.parse::<usize>().ok()) {
                Some(0) | None => {
                    eprintln!("ff: --threads expects a positive integer");
                    return ParseOutcome::Exit(ExitCode::FAILURE);
                }
                Some(n) => threads = n,
            },
            "-x" | "--exec" => {
                let rest: Vec<String> = it.by_ref().collect();
                if rest.is_empty() {
                    eprintln!("ff: --exec requires a command");
                    return ParseOutcome::Exit(ExitCode::FAILURE);
                }
                exec = Some(rest);
                break;
            }
            "--" => {
                positionals.extend(it.by_ref());
                break;
            }
            s if s.starts_with('-') && s.len() > 1 => {
                eprintln!("ff: unknown option '{s}' (ff -h for usage)");
                return ParseOutcome::Exit(ExitCode::FAILURE);
            }
            other => positionals.push(other.to_string()),
        }
    }

    let (pattern, root) = match positionals.len() {
        0 => (None, PathBuf::from(".")),
        1 => (Some(positionals[0].clone()), PathBuf::from(".")),
        _ => (Some(positionals[0].clone()), PathBuf::from(&positionals[1])),
    };

    if !root.exists() {
        eprintln!("ff: search path '{}' does not exist", root.display());
        return ParseOutcome::Exit(ExitCode::FAILURE);
    }
    if !root.is_dir() {
        eprintln!("ff: search path '{}' is not a directory", root.display());
        return ParseOutcome::Exit(ExitCode::FAILURE);
    }

    ParseOutcome::Run(Options {
        pattern,
        root,
        glob,
        full_path,
        sensitive,
        hidden,
        types,
        extensions,
        excludes,
        max_depth,
        absolute,
        print0,
        threads,
        exec,
    })
}

fn err_missing_arg(flag: &str) -> ParseOutcome {
    eprintln!("ff: {flag} requires an argument");
    ParseOutcome::Exit(ExitCode::FAILURE)
}
