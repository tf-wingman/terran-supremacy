//! Descriptor-relative I/O. Never follow symlinks or cross filesystems inside
//! the managed root.
use super::*;
use rustix::fs::{
    AtFlags, Dir, Mode, OFlags, RenameFlags, fchmod, mkdirat, renameat_with, unlinkat,
};
use rustix::io::Errno;
use std::{
    ffi::OsStr,
    fs::File,
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::{Component, Path},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Root,
    Release,
}

#[cfg(target_os = "linux")]
fn open_relative(
    parent: &File,
    name: &OsStr,
    flags: OFlags,
    mode: Mode,
    scope: Scope,
) -> rustix::io::Result<File> {
    use rustix::fs::{ResolveFlags, openat2};
    let mut resolve = ResolveFlags::NO_SYMLINKS | ResolveFlags::BENEATH;
    if scope == Scope::Release {
        resolve |= ResolveFlags::NO_XDEV;
    }
    Ok(openat2(parent, name, flags | OFlags::CLOEXEC, mode, resolve)?.into())
}

#[cfg(target_os = "macos")]
fn open_relative(
    parent: &File,
    name: &OsStr,
    flags: OFlags,
    mode: Mode,
    scope: Scope,
) -> rustix::io::Result<File> {
    use rustix::fs::{FileType, fstat, openat, statat};
    // Walk one child at a time. Pin and check each directory before using
    // it for another lookup, including intermediate components of file reads.
    let mut dir = None;
    let mut parts = Path::new(name).components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(child) = part else {
            return Err(Errno::INVAL);
        };
        let base = dir.as_ref().unwrap_or(parent);
        let (access, mode) = if parts.peek().is_some() {
            (OFlags::DIRECTORY, Mode::empty())
        } else {
            (flags, mode)
        };
        // Darwin lacks O_PATH. Reject special files before opening and
        // recheck the descriptor in case the name was replaced meanwhile.
        let expected = if access == OFlags::RDONLY {
            let info = statat(base, child, AtFlags::SYMLINK_NOFOLLOW)?;
            let kind = FileType::from_raw_mode(info.st_mode);
            if !kind.is_dir() && !kind.is_file() {
                return Err(Errno::INVAL);
            }
            Some((info.st_dev, info.st_ino))
        } else {
            None
        };
        let file = openat(
            base,
            child,
            access | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
            mode,
        )?;
        let info = fstat(&file)?;
        if scope == Scope::Release && fstat(base)?.st_dev != info.st_dev {
            return Err(Errno::XDEV);
        }
        if expected.is_some_and(|id| id != (info.st_dev, info.st_ino)) {
            return Err(Errno::INVAL);
        }
        dir = Some(file.into());
    }
    dir.ok_or(Errno::INVAL)
}

fn directory(parent: &File, name: &OsStr, create: bool, scope: Scope) -> Result<File> {
    let open = || open_relative(parent, name, OFlags::DIRECTORY, Mode::empty(), scope);
    match open() {
        Err(Errno::NOENT) if create => {
            match mkdirat(parent, name, Mode::RWXU) {
                Ok(()) | Err(Errno::EXIST) => (),
                Err(e) => return Err(e.into()),
            }
            Ok(open()?)
        }
        result => Ok(result?),
    }
}

fn project_dir(root: &Path, project: Id, create: bool) -> Result<File> {
    // Allow the server-owned root itself to be on another filesystem.
    let mut dir = File::open(if root.is_absolute() { "/" } else { "." })?;
    for part in root.components() {
        match part {
            Component::RootDir | Component::CurDir => continue,
            Component::Normal(name) => {
                dir = directory(&dir, name, create, Scope::Root)
                    .context("Cannot open the managed projects directory")?;
            }
            _ => anyhow::bail!("Use a project root without parent components"),
        }
    }
    directory(
        &dir,
        OsStr::new(&project.to_string()),
        create,
        Scope::Release,
    )
    .context("Cannot open this project's releases")
}

fn release_dir(project: &File, run: Id) -> Result<File> {
    directory(project, OsStr::new(&run.to_string()), false, Scope::Release)
        .context("Cannot open this release")
}

fn open_entry(parent: &File, path: &str) -> Result<File> {
    #[cfg(target_os = "linux")]
    let access = OFlags::PATH;
    #[cfg(target_os = "macos")]
    let access = OFlags::RDONLY;
    let fd = open_relative(
        parent,
        OsStr::new(path),
        access,
        Mode::empty(),
        Scope::Release,
    )
    .context("Missing or unsafe release entry")?;
    let meta = fd.metadata()?;
    ensure!(
        meta.is_dir() || (meta.is_file() && meta.nlink() == 1),
        "Expected a private regular file or directory in the release"
    );
    ensure!(
        meta.is_dir() || meta.len() <= MAX_FILE as u64,
        "Release file exceeds 128 KiB"
    );
    // Linux inspects via O_PATH before activating a device or opening a FIFO.
    // Reopen that pinned inode, never the mutable user path.
    #[cfg(target_os = "linux")]
    let fd = {
        use std::os::fd::AsRawFd;
        File::open(format!("/proc/self/fd/{}", fd.as_raw_fd()))?
    };
    Ok(fd)
}

fn read_text(file: File, path: &str) -> Result<String> {
    let mut data = String::new();
    file.take(MAX_FILE as u64 + 1)
        .read_to_string(&mut data)
        .with_context(|| format!("Cannot read {path} as UTF-8 source"))?;
    text(path, &data)?;
    Ok(data)
}

fn document_path(path: &str, dir: bool) -> bool {
    if path == DOCS {
        return dir;
    }
    let Some(rest) = path.strip_prefix("DIRECTIVES/") else {
        return false;
    };
    let (run, name) = rest
        .split_once('/')
        .map_or((rest, None), |(run, name)| (run, Some(name)));
    Id::parse_str(run).is_ok_and(|id| id.to_string() == run)
        && match name {
            None => dir,
            Some(name) => !dir && name.strip_suffix(".md").is_some_and(document_slug),
        }
}

/// Read a named source or server-authored document in exactly one release.
pub fn file(root: &Path, project: Id, run: Id, path: &str) -> Result<String> {
    if !document_path(path, false) {
        source_path(path)?;
    }
    let dir = release_dir(&project_dir(root, project, false)?, run)?;
    read_text(open_entry(&dir, path)?, path)
}

#[derive(Default)]
struct Snapshot {
    tree: Tree,
    entries: usize,
    code_bytes: usize,
    doc_bytes: usize,
    docs: usize,
}

impl Snapshot {
    fn scan(&mut self, dir: &File, prefix: &str, history: bool) -> Result<()> {
        for entry in Dir::read_from(dir)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .to_str()
                .context("Invalid release filename")?;
            if matches!(name, "." | "..") {
                continue;
            }
            self.entries += 1;
            ensure!(
                self.entries <= MAX_FILES * 16 + MAX_DOCS * 2 + 1,
                "Too many release entries"
            );
            if !history && (name == DOCS || name.starts_with('.') || sensitive(name)) {
                continue;
            }
            let path = format!("{prefix}{name}");
            let docs = path == DOCS || path.starts_with("DIRECTIVES/");
            if !docs {
                source_path(&path)?;
            }
            let file = open_entry(dir, name)?;
            let is_dir = file.metadata()?.is_dir();
            if docs {
                ensure!(document_path(&path, is_dir), "Unexpected release document");
            }
            if is_dir {
                self.scan(&file, &format!("{path}/"), history)?;
                continue;
            }
            let body = read_text(file, &path)?;
            if docs {
                self.docs += 1;
                self.doc_bytes += body.len();
                ensure!(
                    self.docs <= MAX_DOCS && self.doc_bytes <= MAX_HISTORY,
                    "Document history too large"
                );
            } else {
                self.code_bytes += body.len();
                ensure!(
                    self.tree.len() - self.docs < MAX_FILES && self.code_bytes <= MAX_TOTAL,
                    "Source snapshot too large"
                );
            }
            ensure!(
                self.tree.insert(path, body).is_none(),
                "Release changed while reading"
            );
        }
        Ok(())
    }
}

fn snapshot(project: &File, run: Id, history: bool) -> Result<Tree> {
    let mut snapshot = Snapshot::default();
    snapshot.scan(&release_dir(project, run)?, "", history)?;
    Ok(snapshot.tree)
}

/// Sorted, bounded source context. Document history and credentials never enter
/// the context or consume the source budget.
pub fn source(root: &Path, project: Id, run: Id) -> Result<Vec<(String, String)>> {
    let dir = project_dir(root, project, false)?;
    Ok(snapshot(&dir, run, false)?.into_iter().collect())
}

fn write_new(stage: &File, path: &str, body: &str) -> Result<()> {
    let mut dir = stage.try_clone()?;
    let mut parts = path.rsplitn(2, '/');
    let name = parts.next().context("Missing release file name")?;
    if let Some(parent) = parts.next() {
        for part in parent.split('/') {
            dir = directory(&dir, OsStr::new(part), true, Scope::Release)?;
        }
    }
    // This descriptor is the only writer. Each new inode starts read-only.
    let mut file = open_relative(
        &dir,
        OsStr::new(name),
        OFlags::WRONLY | OFlags::EXCL | OFlags::CREATE,
        Mode::RUSR,
        Scope::Release,
    )?;
    file.write_all(body.as_bytes())?;
    file.sync_all()?;
    Ok(())
}

/// Seal from the bottom up so that each directory is durable before its parent.
fn seal(stage: &File, tree: &Tree) -> Result<()> {
    let mode = Mode::RUSR | Mode::XUSR;
    let mut parents = BTreeSet::new();
    for path in tree.keys() {
        for (i, _) in path.match_indices('/') {
            parents.insert(&path[..i]);
        }
    }
    for parent in parents.into_iter().rev() {
        let dir = directory(stage, OsStr::new(parent), false, Scope::Release)?;
        fchmod(&dir, mode)?;
        dir.sync_all()?;
    }
    fchmod(stage, mode)?;
    stage.sync_all()?;
    Ok(())
}

/// On failure, remove only entries in the private stage. Keep all lookups
/// relative to open directories, even on systems without /proc/self/fd.
fn discard(stage: &File) -> Result<()> {
    fchmod(stage, Mode::RWXU)?;
    for entry in Dir::read_from(stage)? {
        let entry = entry?;
        let name = entry.file_name().to_str()?;
        if matches!(name, "." | "..") {
            continue;
        }
        if entry.file_type().is_dir() {
            discard(&directory(stage, OsStr::new(name), false, Scope::Release)?)?;
            unlinkat(stage, name, AtFlags::REMOVEDIR)?;
        } else {
            unlinkat(stage, name, AtFlags::empty())?;
        }
    }
    Ok(())
}

/// Materialize a fully validated snapshot in a private sibling directory.
/// The single no-replace rename is the commit point for concurrent publishers.
/// The caller owns approval and baseline selection. No project code is executed.
pub fn publish(
    root: &Path,
    project: Id,
    run: Id,
    baseline: Option<Id>,
    output: &Value,
    documents: &[(&str, &str)],
) -> Result<Vec<String>> {
    let project = project_dir(root, project, true)?;
    let mut tree = match baseline {
        Some(id) => {
            snapshot(&project, id, true).context("Cannot seed this release from its baseline")?
        }
        None => Tree::new(),
    };
    let changed = merge(&mut tree, output)?;
    add_documents(&mut tree, run, documents)?;

    let name = format!(".stage-{}", Id::now_v7());
    mkdirat(&project, &name, Mode::RWXU)?;
    let stage =
        directory(&project, OsStr::new(&name), false, Scope::Release).inspect_err(|_| {
            let _ = unlinkat(&project, &name, AtFlags::REMOVEDIR);
        })?;
    let commit = || {
        for (path, body) in &tree {
            write_new(&stage, path, body).with_context(|| format!("Cannot stage {path}"))?;
        }
        seal(&stage, &tree)?;
        renameat_with(
            &project,
            &name,
            &project,
            run.to_string(),
            RenameFlags::NOREPLACE,
        )
        .context("Cannot publish this run. Existing releases cannot be overwritten")
    };
    if let Err(error) = commit() {
        let _ = discard(&stage);
        let _ = unlinkat(&project, &name, AtFlags::REMOVEDIR);
        return Err(error);
    }
    project
        .sync_all()
        .context("Release is visible but directory sync failed")?;
    Ok(changed)
}
