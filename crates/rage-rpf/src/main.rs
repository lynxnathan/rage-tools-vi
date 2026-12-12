//! `rage-tools-vi`: the archive command line, a shim over [`rage_rpf::run`].
use std::env;

fn main() {
    if let Err(error) = rage_rpf::run(env::args_os().skip(1).collect()) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
