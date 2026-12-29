// Finder and the installed command both enter the bundle through this executable.
use std::{env, io, os::unix::process::CommandExt, process::Command};

fn main() -> io::Result<()> {
    let executable = env::current_exe()?.canonicalize()?;
    let contents = executable.parent().unwrap().parent().unwrap();
    Err(Command::new("/bin/bash")
        .arg(contents.join("Resources/scripts/play"))
        .args(env::args_os().skip(1))
        .exec())
}
