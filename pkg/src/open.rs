//! Open below a caller-supplied root without following any child link.
use std::ffi::OsString;
use std::fs::File;
use std::io;
use std::path::Path;

pub(crate) fn is_link(error: &io::Error) -> bool {
    #[cfg(unix)]
    {
        matches!(error.raw_os_error(), Some(code) if code == rustix::io::Errno::LOOP.raw_os_error() || code == rustix::io::Errno::MLINK.raw_os_error())
    }
    #[cfg(not(unix))]
    {
        let _ = error;
        false
    }
}

/// An open refused because the entry is a socket (ENXIO on Linux, EOPNOTSUPP on macOS).
pub(crate) fn is_socket(error: &io::Error) -> bool {
    #[cfg(unix)]
    {
        matches!(error.raw_os_error(), Some(code) if code == rustix::io::Errno::NXIO.raw_os_error() || code == rustix::io::Errno::OPNOTSUPP.raw_os_error())
    }
    #[cfg(not(unix))]
    {
        let _ = error;
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Dir,
    Link,
    Other,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stat {
    pub kind: Kind,
    pub size: u64,
}

/// An open directory reached by the no-follow walk; entries are listed and
/// stat-ed relative to it, never by a path string.
pub(crate) struct Dir {
    #[cfg(unix)]
    fd: File,
    #[cfg(not(unix))]
    path: std::path::PathBuf,
}

#[cfg(unix)]
fn stat_of(s: &rustix::fs::Stat) -> Stat {
    use rustix::fs::FileType;
    Stat {
        kind: match FileType::from_raw_mode(s.st_mode) {
            FileType::RegularFile => Kind::File,
            FileType::Directory => Kind::Dir,
            FileType::Symlink => Kind::Link,
            _ => Kind::Other,
        },
        size: s.st_size as u64,
    }
}

/// Stat one entry of `dir` without following it.
pub(crate) fn stat(dir: &Dir, name: impl AsRef<std::ffi::OsStr>) -> io::Result<Stat> {
    #[cfg(unix)]
    {
        use rustix::fs::{AtFlags, statat};
        Ok(stat_of(&statat(
            &dir.fd,
            name.as_ref(),
            AtFlags::SYMLINK_NOFOLLOW,
        )?))
    }
    #[cfg(not(unix))]
    {
        let m = std::fs::symlink_metadata(dir.path.join(name.as_ref()))?;
        Ok(Stat {
            kind: if m.file_type().is_symlink() {
                Kind::Link
            } else if m.is_dir() {
                Kind::Dir
            } else if m.is_file() {
                Kind::File
            } else {
                Kind::Other
            },
            size: m.len(),
        })
    }
}

#[cfg(all(test, unix))]
type EntryHook = Option<Box<dyn Fn(&std::ffi::OsStr)>>;
#[cfg(all(test, unix))]
thread_local!(pub(crate) static BEFORE_ENTRY_STAT: std::cell::RefCell<EntryHook> =
    const { std::cell::RefCell::new(None) });

#[cfg(all(test, windows))]
type WindowsErrorHook = Option<Box<dyn FnMut(&Path) -> Option<io::Error>>>;
#[cfg(all(test, windows))]
thread_local!(pub(crate) static BEFORE_DIR_METADATA: std::cell::RefCell<WindowsErrorHook> =
    const { std::cell::RefCell::new(None) });
#[cfg(all(test, windows))]
thread_local!(pub(crate) static BEFORE_READ_DIR: std::cell::RefCell<WindowsErrorHook> =
    const { std::cell::RefCell::new(None) });

#[cfg(not(unix))]
fn dir_metadata(path: &Path) -> io::Result<std::fs::Metadata> {
    #[cfg(all(test, windows))]
    if let Some(error) =
        BEFORE_DIR_METADATA.with(|hook| hook.borrow_mut().as_mut().and_then(|hook| hook(path)))
    {
        return Err(error);
    }
    path.metadata()
}

#[cfg(not(unix))]
fn read_directory(path: &Path) -> io::Result<std::fs::ReadDir> {
    #[cfg(all(test, windows))]
    if let Some(error) =
        BEFORE_READ_DIR.with(|hook| hook.borrow_mut().as_mut().and_then(|hook| hook(path)))
    {
        return Err(error);
    }
    std::fs::read_dir(path)
}

#[cfg(all(test, unix))]
impl Dir {
    /// A handle on any open file, to make listing fail in ways a directory cannot.
    pub(crate) fn from_file(fd: File) -> Self {
        Self { fd }
    }
}

pub(crate) struct Entry {
    pub name: OsString,
    pub stat: Stat,
    pub listed_as_file: bool,
}

#[derive(Debug)]
pub(crate) struct ListingError {
    pub name: Option<OsString>,
    pub source: io::Error,
}
impl ListingError {
    pub(crate) fn relative_path(&self, parent: &str) -> String {
        self.name.as_ref().map_or_else(
            || parent.to_owned(),
            |name| format!("{parent}/{}", name.to_string_lossy()),
        )
    }
}

/// The entries of `dir`, sorted by name, each stat-ed without following it.
pub(crate) fn entries(dir: &Dir) -> Result<Vec<Entry>, ListingError> {
    entries_impl(dir, false, false)
}

/// The reader and pack ignore a vanished hidden name, including children of hidden directories.
pub(crate) fn entries_for_pack_or_read(
    dir: &Dir,
    hidden_parent: bool,
) -> Result<Vec<Entry>, ListingError> {
    entries_impl(dir, true, hidden_parent)
}

pub(crate) fn hidden_path(path: &str) -> bool {
    path.split('/').any(|part| part.starts_with('.'))
}

// A Windows delete can deny a stat or open of a hidden name until the delete
// completes. Only a later NotFound proves it vanished; a lasting denial is I/O.
pub(crate) fn stat_for_pack_or_read<T>(
    mut read: impl FnMut() -> io::Result<T>,
    hidden: bool,
) -> io::Result<Option<T>> {
    #[cfg(windows)]
    let mut result = read();
    #[cfg(not(windows))]
    let result = read();
    #[cfg(windows)]
    if hidden {
        for _ in 0..20 {
            if !matches!(&result, Err(e) if e.kind() == io::ErrorKind::PermissionDenied) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            result = read();
        }
    }
    match result {
        Ok(stat) => Ok(Some(stat)),
        Err(error) if hidden && error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn entries_impl(
    dir: &Dir,
    skip_hidden_vanish: bool,
    hidden_parent: bool,
) -> Result<Vec<Entry>, ListingError> {
    let mut list = Vec::new();
    let unnamed = |source| ListingError { name: None, source };
    let read_entry = |name: OsString, listed_as_file| {
        #[cfg(all(test, unix))]
        BEFORE_ENTRY_STAT.with(|hook| {
            if let Some(change) = hook.borrow().as_ref() {
                change(&name);
            }
        });
        let hidden =
            skip_hidden_vanish && (hidden_parent || name.to_string_lossy().starts_with('.'));
        let stat = match stat_for_pack_or_read(|| stat(dir, &name), hidden) {
            Ok(Some(stat)) => stat,
            Ok(None) => return Ok(None),
            Err(source) => {
                return Err(ListingError {
                    name: Some(name),
                    source,
                });
            }
        };
        Ok(Some(Entry {
            name,
            stat,
            listed_as_file,
        }))
    };
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        for entry in rustix::fs::Dir::read_from(&dir.fd).map_err(|e| unnamed(e.into()))? {
            let entry = entry.map_err(|e| unnamed(e.into()))?;
            let name = entry.file_name();
            if name == c"." || name == c".." {
                continue;
            }
            // Where available, retain the type from readdir before looking up the size.
            #[cfg(not(any(
                target_os = "aix",
                target_os = "haiku",
                target_os = "illumos",
                target_os = "nto",
                target_os = "solaris",
                target_os = "vita"
            )))]
            let listed_as_file = entry.file_type() == rustix::fs::FileType::RegularFile;
            #[cfg(any(
                target_os = "aix",
                target_os = "haiku",
                target_os = "illumos",
                target_os = "nto",
                target_os = "solaris",
                target_os = "vita"
            ))]
            let listed_as_file = false;
            if let Some(entry) =
                read_entry(OsString::from_vec(name.to_bytes().to_vec()), listed_as_file)?
            {
                list.push(entry);
            }
        }
    }
    #[cfg(not(unix))]
    for entry in stat_for_pack_or_read(
        || read_directory(&dir.path),
        skip_hidden_vanish && hidden_parent,
    )
    .map_err(unnamed)?
    .into_iter()
    .flatten()
    {
        let entry = entry.map_err(unnamed)?;
        let listed_as_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if let Some(entry) = read_entry(entry.file_name(), listed_as_file)? {
            list.push(entry);
        }
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(list)
}

/// Open the directory `name` of `dir` without following it; a link reports `is_link`.
pub(crate) fn child(dir: &Dir, name: &str) -> io::Result<Dir> {
    #[cfg(unix)]
    {
        use rustix::fs::{AtFlags, FileType, Mode, OFlags, openat, statat};
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW;
        match openat(&dir.fd, name, flags, Mode::empty()) {
            Ok(fd) => Ok(Dir { fd: File::from(fd) }),
            Err(e) if e == rustix::io::Errno::NOTDIR => {
                let link = statat(&dir.fd, name, AtFlags::SYMLINK_NOFOLLOW)
                    .is_ok_and(|s| FileType::from_raw_mode(s.st_mode) == FileType::Symlink);
                Err(io::Error::from(if link {
                    rustix::io::Errno::LOOP
                } else {
                    e
                }))
            }
            Err(e) => Err(e.into()),
        }
    }
    #[cfg(not(unix))]
    {
        let path = dir.path.join(name);
        let kind = std::fs::symlink_metadata(&path)?.file_type();
        if kind.is_symlink() {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        // As O_DIRECTORY on Unix: any other non-directory is NotADirectory, never a handle
        // that a later listing turns into OS error 267 (ERROR_DIRECTORY).
        if !kind.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        Ok(Dir { path })
    }
}

/// Open the directory `name` of `dir`, creating it (mode 0755) when absent.
pub(crate) fn child_or_create(dir: &Dir, name: &str) -> io::Result<Dir> {
    match child(dir, name) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        other => return other,
    }
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, mkdirat};
        mkdirat(&dir.fd, name, Mode::from_raw_mode(0o755))?
    };
    #[cfg(not(unix))]
    std::fs::create_dir(dir.path.join(name))?;
    child(dir, name)
}

/// Create the regular file `name` of `dir` (mode 0644); an existing entry, a link included, is refused.
pub(crate) fn create_file(dir: &Dir, name: &str, bytes: &[u8]) -> io::Result<()> {
    use io::Write;
    #[cfg(unix)]
    let mut file = {
        use rustix::fs::{Mode, OFlags, openat};
        let flags =
            OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::WRONLY | OFlags::CLOEXEC;
        File::from(openat(&dir.fd, name, flags, Mode::from_raw_mode(0o644))?)
    };
    #[cfg(not(unix))]
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.path.join(name))?;
    file.write_all(bytes)
}

/// Remove everything inside `dir`; a link is unlinked, never followed.
pub(crate) fn clear(dir: &Dir) -> io::Result<()> {
    for Entry { name, stat, .. } in entries(dir).map_err(|e| e.source)? {
        let name = name.to_string_lossy();
        if stat.kind == Kind::Dir {
            clear(&child(dir, &name)?)?;
        }
        remove(dir, &name, stat.kind == Kind::Dir)?;
    }
    Ok(())
}
pub(crate) fn remove(dir: &Dir, name: &str, is_dir: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        use rustix::fs::{AtFlags, unlinkat};
        let flags = if is_dir {
            AtFlags::REMOVEDIR
        } else {
            AtFlags::empty()
        };
        Ok(unlinkat(&dir.fd, name, flags)?)
    }
    #[cfg(not(unix))]
    if is_dir {
        std::fs::remove_dir(dir.path.join(name))
    } else {
        std::fs::remove_file(dir.path.join(name))
    }
}

#[cfg(unix)]
fn descend(
    root: &Path,
    relative: &str,
    last: rustix::fs::OFlags,
) -> Result<File, (String, io::Error)> {
    use rustix::fs::{AtFlags, FileType, Mode, OFlags, open, openat, statat};
    // The caller's root may itself contain links (e.g. /tmp on macOS).
    let top = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY;
    let mut parent = File::from(
        open(root, top, Mode::empty()).map_err(|e| (String::new(), io::Error::from(e)))?,
    );
    if relative.is_empty() {
        return Ok(parent);
    }
    let parts: Vec<_> = relative.split('/').collect();
    let mut prefix = String::new();
    for (i, part) in parts.iter().enumerate() {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(part);
        if part.is_empty() || *part == "." || *part == ".." {
            return Err((
                prefix,
                io::Error::new(io::ErrorKind::InvalidInput, "invalid relative path"),
            ));
        }
        let flags = OFlags::NOFOLLOW | if i + 1 == parts.len() { last } else { top };
        let fd = openat(&parent, *part, flags, Mode::empty()).map_err(|mut e| {
            // DIRECTORY|NOFOLLOW may report ENOTDIR for a link. Inspect only
            // the refused entry, relative to the already-open parent.
            if e == rustix::io::Errno::NOTDIR
                && statat(&parent, *part, AtFlags::SYMLINK_NOFOLLOW)
                    .is_ok_and(|s| FileType::from_raw_mode(s.st_mode) == FileType::Symlink)
            {
                e = rustix::io::Errno::LOOP;
            }
            (prefix.clone(), io::Error::from(e))
        })?;
        parent = File::from(fd);
    }
    Ok(parent)
}

/// Open the directory `relative` below `root` ("" is the root itself, which may
/// be a link); no part below the root is followed.
pub(crate) fn dir(root: &Path, relative: &str) -> Result<Dir, (String, io::Error)> {
    #[cfg(unix)]
    {
        use rustix::fs::OFlags;
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY;
        descend(root, relative, flags).map(|fd| Dir { fd })
    }
    #[cfg(not(unix))]
    {
        let path = root.join(relative);
        let metadata = stat_for_pack_or_read(|| dir_metadata(&path), hidden_path(relative))
            .map_err(|e| (relative.into(), e))?
            .ok_or_else(|| {
                (
                    relative.to_owned(),
                    io::Error::from(io::ErrorKind::NotFound),
                )
            })?;
        if !metadata.is_dir() {
            return Err((relative.into(), io::ErrorKind::NotADirectory.into()));
        }
        Ok(Dir { path })
    }
}

/// Open the regular file `relative`; a directory handle reports `IsADirectory`, any other
/// non-regular handle (FIFO, socket, device) reports `InvalidInput`.
pub(crate) fn file(root: &Path, relative: &str) -> Result<File, (String, io::Error)> {
    #[cfg(unix)]
    let file = {
        use rustix::fs::OFlags;
        descend(
            root,
            relative,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK,
        )?
    };
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(root.join(relative))
            .map_err(|e| (relative.into(), e))?;
        if file
            .metadata()
            .map_err(|e| (relative.into(), e))?
            .file_attributes()
            & FILE_ATTRIBUTE_REPARSE_POINT
            != 0
        {
            return Err((
                relative.into(),
                io::Error::new(io::ErrorKind::InvalidInput, "Windows reparse point refused"),
            ));
        }
        file
    };
    let kind = file.metadata().map_err(|e| (relative.into(), e))?;
    if kind.is_dir() {
        return Err((
            relative.into(),
            io::Error::from(io::ErrorKind::IsADirectory),
        ));
    }
    if !kind.is_file() {
        return Err((
            relative.into(),
            io::Error::new(io::ErrorKind::InvalidInput, "expected a regular file"),
        ));
    }
    Ok(file)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn ac3_dir_names_a_link_part() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("real/sub")).unwrap();
        symlink("real", t.path().join("ui")).unwrap();
        let Err((part, e)) = dir(t.path(), "ui/sub") else {
            panic!("expected an error")
        };
        assert_eq!(part, "ui");
        assert!(is_link(&e), "{e}");
    }
    #[test]
    fn ac3_dir_fifo_middle_part_does_not_hang() {
        let t = tempfile::tempdir().unwrap();
        assert!(
            std::process::Command::new("mkfifo")
                .arg(t.path().join("ui"))
                .status()
                .unwrap()
                .success()
        );
        let Err((part, e)) = dir(t.path(), "ui/sub") else {
            panic!("expected an error")
        };
        assert_eq!(part, "ui");
        assert!(!is_link(&e), "{e}");
    }
    #[test]
    fn ac3_dir_root_may_be_a_link() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("real/ui")).unwrap();
        std::fs::write(t.path().join("real/ui/a"), "x").unwrap();
        symlink("real", t.path().join("root")).unwrap();
        let d = dir(&t.path().join("root"), "ui").unwrap();
        let list = entries(&d).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].stat.kind, Kind::File);
    }
}
