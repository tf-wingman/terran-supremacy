//! Keep blocking file dialogs and disk IO off the Bevy update thread.
use super::{
    Event, Outcome,
    files::{self, Export, MAX_IMPORT},
};
use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    thread,
};

pub(super) struct Platform {
    tx: Sender<Outcome>,
    busy: Arc<AtomicBool>,
}
impl Platform {
    pub fn new(tx: Sender<Outcome>) -> Self {
        Self {
            tx,
            busy: Arc::new(AtomicBool::new(false)),
        }
    }

    fn run(&self, job: impl FnOnce() -> Result<Option<Event>, String> + Send + 'static) {
        if self.busy.swap(true, Ordering::Relaxed) {
            let _ = self
                .tx
                .send(Err("A file transfer is already in progress".into()));
            return;
        }
        let tx = self.tx.clone();
        let busy = self.busy.clone();
        let task = thread::Builder::new()
            .name("diagram-file".into())
            .spawn(move || {
                let result = job();
                busy.store(false, Ordering::Relaxed);
                // Canceling the chooser intentionally produces no notification.
                if let Some(outcome) = result.transpose() {
                    let _ = tx.send(outcome);
                }
            });
        if task.is_err() {
            self.busy.store(false, Ordering::Relaxed);
            let _ = self.tx.send(Err("Could not start the file chooser".into()));
        }
    }
    pub fn import(&self) {
        self.run(|| choose(None)?.map(|p| read(&p)).transpose())
    }
    pub fn dropped(&self, path: PathBuf) {
        self.run(move || read(&path).map(Some))
    }
    pub fn save(&self, file: Export) {
        self.run(move || choose(Some(&file))?.map(|p| write(p, &file)).transpose())
    }
}

#[cfg(target_os = "macos")]
fn choose(suggestion: Option<&Export>) -> Result<Option<PathBuf>, String> {
    // Pass the suggested name as data, even when it contains AppleScript syntax.
    let result = Command::new("/usr/bin/osascript")
        .args(["-e", r#"
            on run argv
                try
                    if (count of argv) = 0 then
                        return POSIX path of (choose file with prompt "Import project")
                    end if
                    return POSIX path of (choose file name with prompt "Export" default name (item 1 of argv))
                on error number -128
                    return ""
                end try
            end run
        "#, "--"])
        .args(suggestion.map(|file| &file.name))
        .output()
        .map_err(|_| "Could not start the macOS file chooser")?;
    selection(result)
}

#[cfg(not(target_os = "macos"))]
fn choose(suggestion: Option<&Export>) -> Result<Option<PathBuf>, String> {
    use super::files::ExportKind;

    let mut zenity = Command::new("zenity");
    zenity.arg("--file-selection");
    let mut kde = Command::new("kdialog");
    if let Some(file) = suggestion {
        let title = match file.kind {
            ExportKind::Diagram(_) => "--title=Export diagram",
            ExportKind::Source => "--title=Save source archive",
        };
        let initial = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join(&file.name);
        zenity.args(["--save", title, "--filename"]).arg(&initial);
        kde.arg("--getsavefilename").arg(initial);
    } else {
        zenity.args([
            "--title=Import project",
            "--file-filter=Diagrams | *.drawio *.xml *.svg *.json",
            "--file-filter=All files | *",
        ]);
        kde.args([
            "--getopenfilename",
            ".",
            "Diagrams (*.drawio *.xml *.svg *.json)",
        ]);
    }
    let result = match zenity.output() {
        Err(err) if err.kind() == ErrorKind::NotFound => kde.output(),
        result => result,
    }
    .map_err(|_| "Install zenity or kdialog to choose a file")?;
    if result.status.code() == Some(1) {
        return Ok(None);
    }
    selection(result)
}

fn selection(result: std::process::Output) -> Result<Option<PathBuf>, String> {
    if !result.status.success() {
        return Err("Could not open the file chooser".into());
    }
    let path = String::from_utf8(result.stdout).map_err(|_| "Choose a UTF-8 filename")?;
    let path = path.strip_suffix('\n').unwrap_or(&path);
    Ok((!path.is_empty()).then(|| PathBuf::from(path)))
}

fn read(path: &Path) -> Outcome {
    let info = fs::symlink_metadata(path).map_err(|_| "Cannot locate the selected diagram")?;
    if !info.is_file() {
        return Err("Select a regular diagram file".into());
    }
    if info.len() > MAX_IMPORT as u64 {
        return Err("Choose a diagram up to 8 MiB".into());
    }
    let mut bytes = Vec::with_capacity(info.len() as usize);
    File::open(path)
        .and_then(|f| f.take(MAX_IMPORT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| "Cannot read the selected diagram")?;
    files::decode(&bytes)
}

fn write(mut path: PathBuf, file: &Export) -> Outcome {
    let ext = file.kind.extension();
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        path.add_extension(ext);
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // Enforce no overwrite at open time, even if the chooser checked earlier.
    let mut out = options.open(&path).map_err(|err| match err.kind() {
        ErrorKind::AlreadyExists => "File already exists. Choose a new export name.",
        _ => "Could not create the export file",
    })?;
    out.write_all(&file.bytes)
        .and_then(|_| out.sync_all())
        .map_err(|_| "Could not finish writing the export")?;
    Ok(Event::Saved(
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfer::{Format, Transfer};
    use station::Id;
    use std::time::Duration;

    #[test]
    fn saves_once_and_reopens_a_drop_off_the_editor_thread() {
        let dir = std::env::temp_dir().join(format!("terran-export-{}", Id::now_v7()));
        fs::create_dir(&dir).unwrap();
        let project = station::examples::checklist();
        let mut transfer = Transfer::default();
        for format in [Format::Drawio, Format::Json] {
            let file = format.encode(&project, &project.diagrams[0]).unwrap();
            let stem = dir.join(&project.name);
            let path = dir.join(&file.name);
            assert!(matches!(write(stem, &file), Ok(Event::Saved(_))));
            assert!(write(path.clone(), &file).is_err());
            assert_eq!(fs::read(&path).unwrap(), file.bytes);
            transfer.dropped(path.clone());
            let event = transfer
                .rx
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap();
            let Event::Imported(copy) = event else {
                panic!()
            };
            assert_eq!(copy.name, project.name);
            assert_ne!(copy.id, project.id);
            fs::remove_file(path).unwrap();
        }
        assert!(read(&dir).is_err());
        fs::remove_dir(dir).unwrap();
    }
}
