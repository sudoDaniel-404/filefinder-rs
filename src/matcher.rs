//! Turns parsed CLI options into a single `Matcher` that decides, for each
//! directory entry the walker visits, whether it should be excluded from
//! traversal entirely (pruned) and whether it should be printed as a result.

use std::path::Path;

use regex::{Regex, RegexBuilder};

use crate::cli::{Options, TypeFilter};
use crate::glob::glob_to_regex;

pub struct Matcher {
    pattern: Option<Regex>,
    full_path: bool,
    hidden: bool,
    types: Vec<TypeFilter>,
    extensions: Vec<String>,
    excludes: Vec<String>,
}

#[derive(Clone, Copy)]
pub enum EntryKind {
    File,
    Dir,
    Symlink,
}

impl Matcher {
    pub fn build(opts: &Options) -> Result<Matcher, String> {
        let pattern = match &opts.pattern {
            None => None,
            Some(p) => {
                let pattern_src = if opts.glob {
                    glob_to_regex(p, !opts.full_path)
                } else {
                    p.clone()
                };
                let sensitive = opts
                    .sensitive
                    .unwrap_or_else(|| p.chars().any(|c| c.is_ascii_uppercase()));
                let re = RegexBuilder::new(&pattern_src)
                    .case_insensitive(!sensitive)
                    .build()
                    .map_err(|e| format!("invalid pattern: {e}"))?;
                Some(re)
            }
        };

        Ok(Matcher {
            pattern,
            full_path: opts.full_path,
            hidden: opts.hidden,
            types: opts.types.clone(),
            extensions: opts
                .extensions
                .iter()
                .map(|e| e.to_ascii_lowercase())
                .collect(),
            excludes: opts.excludes.clone(),
        })
    }

    /// Should the walker prune this directory (not descend into it) or skip
    /// this entry (not even consider it for printing)? Applies to every
    /// entry, directories included, so an excluded directory's whole subtree
    /// is skipped rather than just the directory itself.
    pub fn is_pruned(&self, path: &Path) -> bool {
        if !self.hidden && is_hidden(path) {
            return true;
        }
        if !self.excludes.is_empty() {
            let path_str = path.to_string_lossy();
            if self
                .excludes
                .iter()
                .any(|ex| path_str.contains(ex.as_str()))
            {
                return true;
            }
        }
        false
    }

    /// Should this entry be reported as a result (assuming it wasn't
    /// pruned)?
    pub fn is_match(&self, path: &Path, kind: &EntryKind) -> bool {
        if !self.types.is_empty() {
            let ok = self.types.iter().any(|t| {
                matches!(
                    (t, kind),
                    (TypeFilter::File, EntryKind::File)
                        | (TypeFilter::Dir, EntryKind::Dir)
                        | (TypeFilter::Symlink, EntryKind::Symlink)
                )
            });
            if !ok {
                return false;
            }
        }

        if !self.extensions.is_empty() {
            let ext_ok = path
                .extension()
                .map(|e| {
                    self.extensions
                        .contains(&e.to_string_lossy().to_ascii_lowercase())
                })
                .unwrap_or(false);
            if !ext_ok {
                return false;
            }
        }

        if let Some(re) = &self.pattern {
            let haystack = if self.full_path {
                path.to_string_lossy().into_owned()
            } else {
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            };
            if !re.is_match(&haystack) {
                return false;
            }
        }

        true
    }
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.starts_with('.') && s != "." && s != "..")
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::ParseOutcome;

    fn opts_for(args: &[&str]) -> Options {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        match crate::cli::parse(args) {
            ParseOutcome::Run(o) => o,
            ParseOutcome::Exit(_) => panic!("expected Run"),
        }
    }

    #[test]
    fn hidden_files_pruned_by_default() {
        let opts = opts_for(&["pattern", "."]);
        let m = Matcher::build(&opts).unwrap();
        assert!(m.is_pruned(Path::new("./.hidden")));
        assert!(!m.is_pruned(Path::new("./visible")));
    }

    #[test]
    fn hidden_flag_allows_dotfiles() {
        let opts = opts_for(&["-H", "pattern", "."]);
        let m = Matcher::build(&opts).unwrap();
        assert!(!m.is_pruned(Path::new("./.hidden")));
    }

    #[test]
    fn extension_filter() {
        let opts = opts_for(&["-e", "rs", "."]);
        let m = Matcher::build(&opts).unwrap();
        assert!(m.is_match(Path::new("main.rs"), &EntryKind::File));
        assert!(!m.is_match(Path::new("main.py"), &EntryKind::File));
    }

    #[test]
    fn type_filter() {
        let opts = opts_for(&["-t", "d", "."]);
        let m = Matcher::build(&opts).unwrap();
        assert!(m.is_match(Path::new("somedir"), &EntryKind::Dir));
        assert!(!m.is_match(Path::new("somefile"), &EntryKind::File));
    }
}
