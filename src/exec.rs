//! `-x/--exec`: run a user-supplied command once per result, substituting
//! `{}` with the matched path. This runs exactly the command the person
//! typed - it is the same kind of "run what I tell you" feature `find
//! -exec` and `fd -x` have; it does not invent, download, or hide anything
//! of its own.

use std::path::Path;
use std::process::Command;

pub fn run(template: &[String], path: &Path) {
    let path_str = path.to_string_lossy();
    let mut parts = template.iter().map(|arg| {
        if arg == "{}" {
            path_str.to_string()
        } else {
            arg.replace("{}", &path_str)
        }
    });

    let Some(program) = parts.next() else { return };
    let status = Command::new(program).args(parts).status();
    if let Err(e) = status {
        eprintln!("ff: failed to run command for {}: {e}", path.display());
    }
}
