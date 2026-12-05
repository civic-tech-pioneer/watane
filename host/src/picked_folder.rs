//! Checked relative paths and per-root quota accounting for a host-made folder (TECHNICAL 6.13).

/// Maximum aggregate bytes in ordinary files below one root.
pub const MAX_BYTES: u64 = 256 << 20;
/// Maximum aggregate directory entries below one root.
pub const MAX_ENTRIES: u64 = 10_000;
/// Maximum bytes accepted or returned by one operation.
pub const MAX_OPERATION_BYTES: usize = 8 << 20;
/// Maximum number of relative path components.
pub const MAX_DEPTH: usize = 32;
/// Maximum number of folder operations in one mod call.
pub const MAX_OPERATIONS: u32 = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FolderError {
    BadPath,
    TooLarge,
}

/// An operation-local budget. The runtime owns one value per call.
#[derive(Debug, Default)]
pub struct OperationBudget(u32);

impl OperationBudget {
    pub fn charge(&mut self) -> Result<(), FolderError> {
        if self.0 >= MAX_OPERATIONS {
            return Err(FolderError::TooLarge);
        }
        self.0 += 1;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Usage {
    pub bytes: u64,
    pub entries: u64,
}

impl Usage {
    /// Check the projected entire root before a mutation is committed.
    pub fn replacing(
        self,
        old_bytes: u64,
        new_bytes: u64,
        added_entries: u64,
    ) -> Result<Self, FolderError> {
        let bytes = self
            .bytes
            .checked_sub(old_bytes)
            .and_then(|n| n.checked_add(new_bytes))
            .ok_or(FolderError::TooLarge)?;
        let entries = self
            .entries
            .checked_add(added_entries)
            .ok_or(FolderError::TooLarge)?;
        if bytes > MAX_BYTES || entries > MAX_ENTRIES || new_bytes > MAX_OPERATION_BYTES as u64 {
            return Err(FolderError::TooLarge);
        }
        Ok(Self { bytes, entries })
    }
}

/// Validate a mod-supplied path before any descriptor-relative walk.
pub fn components(path: &str, list_root: bool) -> Result<Vec<&str>, FolderError> {
    if list_root && path.is_empty() {
        return Ok(Vec::new());
    }
    if path.is_empty() || path.len() > 4096 {
        return Err(FolderError::BadPath);
    }
    let parts: Vec<_> = path.split('/').collect();
    if parts.len() > MAX_DEPTH || parts.iter().any(|part| !valid_component(part)) {
        return Err(FolderError::BadPath);
    }
    Ok(parts)
}

fn valid_component(part: &str) -> bool {
    if part.is_empty()
        || part.len() > 255
        || part == "."
        || part == ".."
        || part.ends_with([' ', '.'])
        || part
            .chars()
            .any(|c| c.is_control() || c == '\\' || c == ':')
    {
        return false;
    }
    let stem = part.split('.').next().unwrap_or_default().to_uppercase();
    !matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "CONIN$"
            | "CONOUT$"
            | "CLOCK$"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
            | "COM¹"
            | "COM²"
            | "COM³"
            | "LPT¹"
            | "LPT²"
            | "LPT³"
    )
}

#[cfg(unix)]
mod unix_store {
    fn device_id<T: TryInto<u64>>(id: T) -> Result<u64, super::StoreError> {
        id.try_into().map_err(|_| super::StoreError::OutsideRoot)
    }
    use super::{
        FolderError, MAX_BYTES, MAX_DEPTH, MAX_ENTRIES, MAX_OPERATION_BYTES, Usage, components,
    };
    use rustix::fs::{self, AtFlags, Dir, Mode, OFlags};
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::OwnedFd;
    use std::path::{Path, PathBuf};

    #[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
    pub struct FolderBinding {
        pub name: String,
        pub device: u64,
        pub inode: u64,
    }

    #[derive(Debug)]
    pub enum StoreError {
        BadPath,
        OutsideRoot,
        NotFound,
        NotRegular,
        TooLarge,
        Exists,
        NotEmpty,
        Io(std::io::Error),
    }

    impl From<FolderError> for StoreError {
        fn from(error: FolderError) -> Self {
            match error {
                FolderError::BadPath => Self::BadPath,
                FolderError::TooLarge => Self::TooLarge,
            }
        }
    }

    fn map(error: rustix::io::Errno) -> StoreError {
        match error {
            rustix::io::Errno::NOENT => StoreError::NotFound,
            rustix::io::Errno::LOOP => StoreError::OutsideRoot,
            rustix::io::Errno::NOTDIR => StoreError::OutsideRoot,
            rustix::io::Errno::EXIST => StoreError::Exists,
            rustix::io::Errno::NOTEMPTY => StoreError::NotEmpty,
            _ => StoreError::Io(error.into()),
        }
    }

    #[derive(Debug)]
    pub struct FolderStore {
        parent: PathBuf,
    }
    impl FolderStore {
        pub fn new(home: &Path) -> Result<Self, StoreError> {
            let parent = home.join("folders");
            if !parent.exists() {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&parent)
                    .map_err(StoreError::Io)?;
            }
            let meta = std::fs::symlink_metadata(&parent).map_err(StoreError::Io)?;
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            if !meta.file_type().is_dir()
                || meta.permissions().mode() & 0o077 != 0
                || meta.uid() != rustix::process::geteuid().as_raw()
            {
                return Err(StoreError::OutsideRoot);
            }
            Ok(Self { parent })
        }
        fn parent(&self) -> Result<OwnedFd, StoreError> {
            fs::openat(
                fs::CWD,
                &self.parent,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(map)
        }
        pub fn create(&self) -> Result<FolderBinding, StoreError> {
            let parent = self.parent()?;
            for _ in 0..8 {
                let mut random = [0u8; 16];
                getrandom::fill(&mut random)
                    .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
                let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
                match fs::mkdirat(&parent, &name, Mode::from_raw_mode(0o700)) {
                    Ok(()) => {
                        let root = fs::openat(
                            &parent,
                            &name,
                            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                            Mode::empty(),
                        )
                        .map_err(map)?;
                        let stat = fs::fstat(&root).map_err(map)?;
                        return Ok(FolderBinding {
                            name,
                            device: device_id(stat.st_dev)?,
                            inode: stat.st_ino,
                        });
                    }
                    Err(rustix::io::Errno::EXIST) => continue,
                    Err(e) => return Err(map(e)),
                }
            }
            Err(StoreError::Exists)
        }
        pub fn delete(&self, binding: &FolderBinding) -> Result<(), StoreError> {
            let root = self.root(binding)?;
            root.purge()?;
            let parent = self.parent()?;
            let stat =
                fs::statat(&parent, &binding.name, AtFlags::SYMLINK_NOFOLLOW).map_err(map)?;
            if device_id(stat.st_dev)? != binding.device
                || stat.st_ino != binding.inode
                || stat.st_mode & 0o077 != 0
                || stat.st_uid != rustix::process::geteuid().as_raw()
            {
                return Err(StoreError::OutsideRoot);
            }
            fs::unlinkat(&parent, &binding.name, AtFlags::REMOVEDIR).map_err(map)
        }
        pub fn root(&self, binding: &FolderBinding) -> Result<FolderRoot, StoreError> {
            if binding.name.len() != 32 || !binding.name.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(StoreError::OutsideRoot);
            }
            let parent = self.parent()?;
            let fd = fs::openat(
                &parent,
                &binding.name,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(map)?;
            let stat = fs::fstat(&fd).map_err(map)?;
            if device_id(stat.st_dev)? != binding.device || stat.st_ino != binding.inode {
                return Err(StoreError::OutsideRoot);
            }
            Ok(FolderRoot { fd })
        }
    }
    #[derive(Debug)]
    pub struct FolderRoot {
        fd: OwnedFd,
    }
    impl FolderRoot {
        fn names(fd: &OwnedFd) -> Result<Vec<String>, StoreError> {
            let mut names = Vec::new();
            for item in Dir::read_from(fd).map_err(map)? {
                let entry = item.map_err(map)?;
                let name = entry
                    .file_name()
                    .to_str()
                    .map_err(|_| StoreError::NotRegular)?;
                if name != "." && name != ".." {
                    names.push(name.to_owned());
                }
                if names.len() > MAX_ENTRIES as usize {
                    return Err(StoreError::TooLarge);
                }
            }
            Ok(names)
        }
        fn purge(&self) -> Result<(), StoreError> {
            struct Frame {
                fd: OwnedFd,
                names: Vec<String>,
                next: usize,
                remove_name: Option<String>,
            }
            let root = fs::openat(
                &self.fd,
                ".",
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(map)?;
            let device = fs::fstat(&root).map_err(map)?.st_dev;
            let names = Self::names(&root)?;
            let mut stack = vec![Frame {
                fd: root,
                names,
                next: 0,
                remove_name: None,
            }];
            while let Some(frame) = stack.last_mut() {
                if frame.next == frame.names.len() {
                    let finished = stack.pop().expect("frame exists");
                    if let Some(name) = finished.remove_name {
                        let parent = &stack.last().expect("child has parent").fd;
                        fs::unlinkat(parent, name, AtFlags::REMOVEDIR).map_err(map)?;
                    }
                    continue;
                }
                let name = frame.names[frame.next].clone();
                frame.next += 1;
                let stat = fs::statat(&frame.fd, &name, AtFlags::SYMLINK_NOFOLLOW).map_err(map)?;
                let kind = fs::FileType::from_raw_mode(stat.st_mode);
                if kind == fs::FileType::Directory {
                    if stat.st_dev != device {
                        return Err(StoreError::OutsideRoot);
                    }
                    if stack.len() >= MAX_DEPTH {
                        return Err(StoreError::TooLarge);
                    }
                    let child = fs::openat(
                        &stack.last().expect("frame exists").fd,
                        &name,
                        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                        Mode::empty(),
                    )
                    .map_err(map)?;
                    let names = Self::names(&child)?;
                    stack.push(Frame {
                        fd: child,
                        names,
                        next: 0,
                        remove_name: Some(name),
                    });
                } else {
                    let parent = &stack.last().expect("frame exists").fd;
                    fs::unlinkat(parent, name, AtFlags::empty()).map_err(map)?;
                }
            }
            Ok(())
        }
        fn directory(&self, parts: &[&str], create: bool) -> Result<OwnedFd, StoreError> {
            let mut fd = fs::openat(
                &self.fd,
                ".",
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(map)?;
            for part in parts {
                if create {
                    match fs::statat(&fd, *part, AtFlags::SYMLINK_NOFOLLOW) {
                        Err(rustix::io::Errno::NOENT) => {
                            if self.usage()?.entries >= MAX_ENTRIES {
                                return Err(StoreError::TooLarge);
                            }
                            fs::mkdirat(&fd, *part, Mode::from_raw_mode(0o700)).map_err(map)?;
                        }
                        Ok(stat)
                            if fs::FileType::from_raw_mode(stat.st_mode)
                                == fs::FileType::Directory => {}
                        Ok(_) => return Err(StoreError::OutsideRoot),
                        Err(e) => return Err(map(e)),
                    }
                }
                fd = fs::openat(
                    &fd,
                    *part,
                    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                    Mode::empty(),
                )
                .map_err(map)?;
            }
            Ok(fd)
        }
        fn parent_and_leaf(
            &self,
            path: &str,
            create: bool,
        ) -> Result<(OwnedFd, String), StoreError> {
            let parts = components(path, false)?;
            let (parents, leaf) = parts.split_at(parts.len() - 1);
            Ok((self.directory(parents, create)?, leaf[0].to_owned()))
        }
        pub fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
            let (dir, leaf) = self.parent_and_leaf(path, false)?;
            let fd = fs::openat(
                &dir,
                &leaf,
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(map)?;
            let stat = fs::fstat(&fd).map_err(map)?;
            if fs::FileType::from_raw_mode(stat.st_mode) != fs::FileType::RegularFile
                || stat.st_nlink != 1
            {
                return Err(StoreError::NotRegular);
            }
            if stat.st_size > MAX_OPERATION_BYTES as i64 {
                return Err(StoreError::TooLarge);
            }
            let mut bytes = Vec::new();
            File::from(fd)
                .take((MAX_OPERATION_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(StoreError::Io)?;
            if bytes.len() > MAX_OPERATION_BYTES {
                return Err(StoreError::TooLarge);
            }
            Ok(bytes)
        }
        pub fn list(&self, path: &str) -> Result<Vec<String>, StoreError> {
            let parts = components(path, true)?;
            let dir = self.directory(&parts, false)?;
            let mut result = Vec::new();
            let mut bytes = 0usize;
            for item in Dir::read_from(&dir).map_err(map)? {
                let entry = item.map_err(map)?;
                let name = entry
                    .file_name()
                    .to_str()
                    .map_err(|_| StoreError::NotRegular)?;
                if name == "." || name == ".." {
                    continue;
                }
                bytes += name.len();
                if bytes > MAX_OPERATION_BYTES || result.len() >= MAX_ENTRIES as usize {
                    return Err(StoreError::TooLarge);
                }
                result.push(name.to_owned());
            }
            result.sort();
            Ok(result)
        }
        fn usage(&self) -> Result<Usage, StoreError> {
            let mut total = Usage::default();
            let mut stack = vec![(self.directory(&[], false)?, 0usize)];
            while let Some((dir, depth)) = stack.pop() {
                for item in Dir::read_from(&dir).map_err(map)? {
                    let entry = item.map_err(map)?;
                    let name = entry.file_name();
                    if name.to_bytes() == b"." || name.to_bytes() == b".." {
                        continue;
                    }
                    total.entries += 1;
                    if total.entries > MAX_ENTRIES {
                        return Err(StoreError::TooLarge);
                    }
                    let stat = fs::statat(&dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(map)?;
                    let kind = fs::FileType::from_raw_mode(stat.st_mode);
                    if kind == fs::FileType::Directory {
                        if depth >= MAX_DEPTH {
                            return Err(StoreError::TooLarge);
                        }
                        if stat.st_dev != fs::fstat(&self.fd).map_err(map)?.st_dev {
                            return Err(StoreError::OutsideRoot);
                        }
                        stack.push((
                            fs::openat(
                                &dir,
                                name,
                                OFlags::RDONLY
                                    | OFlags::DIRECTORY
                                    | OFlags::NOFOLLOW
                                    | OFlags::CLOEXEC,
                                Mode::empty(),
                            )
                            .map_err(map)?,
                            depth + 1,
                        ));
                    } else if kind == fs::FileType::RegularFile && stat.st_nlink == 1 {
                        total.bytes = total
                            .bytes
                            .checked_add(stat.st_size as u64)
                            .ok_or(StoreError::TooLarge)?;
                        if total.bytes > MAX_BYTES {
                            return Err(StoreError::TooLarge);
                        }
                    } else {
                        return Err(StoreError::NotRegular);
                    }
                }
            }
            Ok(total)
        }
        pub fn remove(&self, path: &str) -> Result<(), StoreError> {
            let (dir, leaf) = self.parent_and_leaf(path, false)?;
            let stat = fs::statat(&dir, &leaf, AtFlags::SYMLINK_NOFOLLOW).map_err(map)?;
            let kind = fs::FileType::from_raw_mode(stat.st_mode);
            let flags = if kind == fs::FileType::Directory {
                AtFlags::REMOVEDIR
            } else if kind == fs::FileType::RegularFile && stat.st_nlink == 1 {
                AtFlags::empty()
            } else {
                return Err(if kind == fs::FileType::Symlink {
                    StoreError::OutsideRoot
                } else {
                    StoreError::NotRegular
                });
            };
            fs::unlinkat(&dir, &leaf, flags).map_err(map)
        }
        pub fn rename(&self, from: &str, to: &str) -> Result<(), StoreError> {
            let (src, source) = self.parent_and_leaf(from, false)?;
            let (dst, target) = self.parent_and_leaf(to, false)?;
            let stat = fs::statat(&src, &source, AtFlags::SYMLINK_NOFOLLOW).map_err(map)?;
            let kind = fs::FileType::from_raw_mode(stat.st_mode);
            if kind != fs::FileType::Directory
                && (kind != fs::FileType::RegularFile || stat.st_nlink != 1)
            {
                return Err(if kind == fs::FileType::Symlink {
                    StoreError::OutsideRoot
                } else {
                    StoreError::NotRegular
                });
            }
            if fs::statat(&dst, &target, AtFlags::SYMLINK_NOFOLLOW).is_ok() {
                return Err(StoreError::Exists);
            }
            fs::renameat_with(&src, &source, &dst, &target, fs::RenameFlags::NOREPLACE).map_err(map)
        }
        pub fn write(&self, path: &str, bytes: &[u8]) -> Result<(), StoreError> {
            if bytes.len() > MAX_OPERATION_BYTES {
                return Err(StoreError::TooLarge);
            }
            let (dir, leaf) = self.parent_and_leaf(path, true)?;
            let (old, new_entry) = match fs::statat(&dir, &leaf, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat)
                    if fs::FileType::from_raw_mode(stat.st_mode) == fs::FileType::RegularFile
                        && stat.st_nlink == 1 =>
                {
                    (stat.st_size as u64, false)
                }
                Ok(stat) => {
                    return Err(
                        if fs::FileType::from_raw_mode(stat.st_mode) == fs::FileType::Symlink {
                            StoreError::OutsideRoot
                        } else {
                            StoreError::NotRegular
                        },
                    );
                }
                Err(rustix::io::Errno::NOENT) => (0, true),
                Err(e) => return Err(map(e)),
            };
            self.usage()?
                .replacing(old, bytes.len() as u64, u64::from(new_entry))?;
            let mut random = [0u8; 16];
            getrandom::fill(&mut random)
                .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
            let temp: String = random.iter().map(|b| format!(".{b:02x}")).collect();
            let fd = fs::openat(
                &dir,
                &temp,
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::from_raw_mode(0o600),
            )
            .map_err(map)?;
            let write = File::from(fd).write_all(bytes).map_err(StoreError::Io);
            if write.is_ok() {
                fs::renameat(&dir, &temp, &dir, &leaf).map_err(map)?;
            } else {
                let _ = fs::unlinkat(&dir, &temp, AtFlags::empty());
            }
            write
        }
    }
}
#[cfg(unix)]
pub use unix_store::{FolderBinding, FolderRoot, FolderStore, StoreError};

#[cfg(windows)]
mod windows_store {
    use super::{
        FolderError, MAX_BYTES, MAX_DEPTH, MAX_ENTRIES, MAX_OPERATION_BYTES, Usage, components,
    };
    use std::fs;
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use watane_log_windows_fs as win;

    #[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
    pub struct FolderBinding {
        pub name: String,
        pub device: u64,
        pub inode: u64,
    }
    #[derive(Debug)]
    pub enum StoreError {
        BadPath,
        OutsideRoot,
        NotFound,
        NotRegular,
        TooLarge,
        Exists,
        NotEmpty,
        Io(std::io::Error),
    }
    impl From<FolderError> for StoreError {
        fn from(error: FolderError) -> Self {
            match error {
                FolderError::BadPath => Self::BadPath,
                FolderError::TooLarge => Self::TooLarge,
            }
        }
    }
    fn map(error: std::io::Error) -> StoreError {
        match error.kind() {
            std::io::ErrorKind::NotFound => StoreError::NotFound,
            std::io::ErrorKind::AlreadyExists => StoreError::Exists,
            std::io::ErrorKind::DirectoryNotEmpty => StoreError::NotEmpty,
            _ => StoreError::Io(error),
        }
    }
    #[derive(Debug)]
    pub struct FolderStore {
        parent: PathBuf,
        parent_file: fs::File,
    }
    impl FolderStore {
        pub fn new(home: &Path) -> Result<Self, StoreError> {
            let parent = home.join("folders");
            if !parent.exists() {
                win::create_dir(&parent).map_err(map)?;
            }
            let parent_file = win::private_dir(&parent).map_err(|_| StoreError::OutsideRoot)?;
            Ok(Self {
                parent,
                parent_file,
            })
        }
        pub fn create(&self) -> Result<FolderBinding, StoreError> {
            for _ in 0..8 {
                let mut random = [0u8; 16];
                getrandom::fill(&mut random)
                    .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
                let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
                let path = self.parent.join(&name);
                match win::create_dir(&path) {
                    Ok(()) => {
                        let file = win::private_dir(&path).map_err(|_| StoreError::OutsideRoot)?;
                        let (device, inode) = win::file_id(&file).map_err(map)?;
                        return Ok(FolderBinding {
                            name,
                            device,
                            inode,
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(map(e)),
                }
            }
            Err(StoreError::Exists)
        }
        pub fn root(&self, binding: &FolderBinding) -> Result<FolderRoot, StoreError> {
            if binding.name.len() != 32 || !binding.name.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(StoreError::OutsideRoot);
            }
            let path = self.parent.join(&binding.name);
            let file = win::private_dir(&path).map_err(|_| StoreError::OutsideRoot)?;
            if win::file_id(&file).map_err(map)? != (binding.device, binding.inode) {
                return Err(StoreError::OutsideRoot);
            }
            Ok(FolderRoot {
                path,
                _parent_file: self.parent_file.try_clone().map_err(map)?,
                root_file: file,
            })
        }
        pub fn delete(&self, binding: &FolderBinding) -> Result<(), StoreError> {
            let root = self.root(binding)?;
            root.purge()?;
            self.root(binding)?;
            let path = root.path.clone();
            drop(root);
            fs::remove_dir(path).map_err(map)
        }
    }
    #[derive(Debug)]
    pub struct FolderRoot {
        path: PathBuf,
        _parent_file: fs::File,
        root_file: fs::File,
    }
    struct CheckedPath {
        path: PathBuf,
        _guards: Vec<fs::File>,
    }
    impl FolderRoot {
        fn checked(
            &self,
            path: &str,
            list_root: bool,
            create: bool,
        ) -> Result<CheckedPath, StoreError> {
            let parts = components(path, list_root)?;
            let mut current = self.path.clone();
            let mut guards = Vec::new();
            for (index, part) in parts.iter().enumerate() {
                current.push(part);
                if index + 1 == parts.len() {
                    break;
                }
                if create && !current.exists() {
                    if self.usage()?.entries >= MAX_ENTRIES {
                        return Err(StoreError::TooLarge);
                    }
                    win::create_dir(&current).map_err(map)?;
                }
                let file = win::open_path(&current, false).map_err(map)?;
                if !matches!(win::kind(&file).map_err(map)?, win::FileKind::Directory) {
                    return Err(StoreError::OutsideRoot);
                }
                win::check_owner_only(&file).map_err(|_| StoreError::OutsideRoot)?;
                guards.push(file);
            }
            Ok(CheckedPath {
                path: current,
                _guards: guards,
            })
        }
        fn regular(path: &Path) -> Result<fs::File, StoreError> {
            let file = win::open_path(path, false).map_err(map)?;
            if matches!(win::kind(&file).map_err(map)?, win::FileKind::ReparsePoint) {
                return Err(StoreError::OutsideRoot);
            }
            if !matches!(
                win::kind(&file).map_err(map)?,
                win::FileKind::Regular { links: 1 }
            ) {
                return Err(StoreError::NotRegular);
            }
            Ok(file)
        }
        pub fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
            let path = self.checked(path, false, false)?;
            let file = Self::regular(&path.path)?;
            if file.metadata().map_err(map)?.len() > MAX_OPERATION_BYTES as u64 {
                return Err(StoreError::TooLarge);
            }
            let mut bytes = Vec::new();
            file.take((MAX_OPERATION_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(map)?;
            if bytes.len() > MAX_OPERATION_BYTES {
                return Err(StoreError::TooLarge);
            }
            Ok(bytes)
        }
        pub fn list(&self, path: &str) -> Result<Vec<String>, StoreError> {
            let path = self.checked(path, true, false)?;
            let file = win::open_path(&path.path, false).map_err(map)?;
            if !matches!(win::kind(&file).map_err(map)?, win::FileKind::Directory) {
                return Err(StoreError::NotRegular);
            }
            let mut names = Vec::new();
            let mut bytes = 0;
            for entry in fs::read_dir(&path.path).map_err(map)? {
                let name = entry
                    .map_err(map)?
                    .file_name()
                    .into_string()
                    .map_err(|_| StoreError::NotRegular)?;
                bytes += name.len();
                if bytes > MAX_OPERATION_BYTES || names.len() >= MAX_ENTRIES as usize {
                    return Err(StoreError::TooLarge);
                }
                names.push(name);
            }
            names.sort();
            Ok(names)
        }
        fn usage(&self) -> Result<Usage, StoreError> {
            let mut usage = Usage::default();
            let mut guards = Vec::new();
            let mut stack = vec![(
                self.path.clone(),
                self.root_file.try_clone().map_err(map)?,
                0,
            )];
            while let Some((dir, _guard, depth)) = stack.pop() {
                for entry in fs::read_dir(&dir).map_err(map)? {
                    let path = entry.map_err(map)?.path();
                    usage.entries += 1;
                    if usage.entries > MAX_ENTRIES {
                        return Err(StoreError::TooLarge);
                    }
                    let file = win::open_path(&path, false).map_err(map)?;
                    match win::kind(&file).map_err(map)? {
                        win::FileKind::Directory if depth < MAX_DEPTH => {
                            guards.push(file.try_clone().map_err(map)?);
                            stack.push((path, file, depth + 1))
                        }
                        win::FileKind::Directory => return Err(StoreError::TooLarge),
                        win::FileKind::Regular { links: 1 } => {
                            usage.bytes = usage
                                .bytes
                                .checked_add(file.metadata().map_err(map)?.len())
                                .ok_or(StoreError::TooLarge)?;
                            if usage.bytes > MAX_BYTES {
                                return Err(StoreError::TooLarge);
                            }
                        }
                        _ => return Err(StoreError::NotRegular),
                    }
                }
            }
            Ok(usage)
        }
        pub fn write(&self, path: &str, bytes: &[u8]) -> Result<(), StoreError> {
            if bytes.len() > MAX_OPERATION_BYTES {
                return Err(StoreError::TooLarge);
            }
            let path = self.checked(path, false, true)?;
            let (old, added) = match Self::regular(&path.path) {
                Ok(file) => (file.metadata().map_err(map)?.len(), 0),
                Err(StoreError::NotFound) => (0, 1),
                Err(error) => return Err(error),
            };
            self.usage()?.replacing(old, bytes.len() as u64, added)?;
            let mut random = [0u8; 16];
            getrandom::fill(&mut random)
                .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
            let temp = path.path.with_file_name(format!(
                ".{}",
                random
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            ));
            let mut file = win::create_file(&temp).map_err(map)?;
            let result = file.write_all(bytes).map_err(map);
            drop(file);
            if result.is_ok() {
                win::publish(&temp, &path.path, true).map_err(map)?;
            } else {
                let _ = fs::remove_file(&temp);
            }
            result
        }
        pub fn remove(&self, path: &str) -> Result<(), StoreError> {
            let path = self.checked(path, false, false)?;
            let file = win::open_path(&path.path, false).map_err(map)?;
            let kind = win::kind(&file).map_err(map)?;
            drop(file);
            match kind {
                win::FileKind::Directory => fs::remove_dir(&path.path).map_err(map),
                win::FileKind::Regular { links: 1 } => fs::remove_file(&path.path).map_err(map),
                win::FileKind::ReparsePoint => Err(StoreError::OutsideRoot),
                _ => Err(StoreError::NotRegular),
            }
        }
        pub fn rename(&self, from: &str, to: &str) -> Result<(), StoreError> {
            let src = self.checked(from, false, false)?;
            let dst = self.checked(to, false, false)?;
            let file = win::open_path(&src.path, false).map_err(map)?;
            let kind = win::kind(&file).map_err(map)?;
            if matches!(&kind, win::FileKind::ReparsePoint) {
                return Err(StoreError::OutsideRoot);
            }
            if !matches!(
                kind,
                win::FileKind::Directory | win::FileKind::Regular { links: 1 }
            ) {
                return Err(StoreError::NotRegular);
            }
            if dst.path.exists() {
                return Err(StoreError::Exists);
            }
            drop(file);
            fs::rename(&src.path, &dst.path).map_err(map)
        }
        fn purge(&self) -> Result<(), StoreError> {
            let mut stack = vec![(
                self.path.clone(),
                Some(self.root_file.try_clone().map_err(map)?),
                false,
                0,
            )];
            while let Some((dir, guard, done, depth)) = stack.pop() {
                if done {
                    drop(guard);
                    if dir != self.path {
                        fs::remove_dir(dir).map_err(map)?;
                    }
                    continue;
                }
                if depth > MAX_DEPTH {
                    return Err(StoreError::TooLarge);
                }
                stack.push((dir.clone(), guard, true, depth));
                for entry in fs::read_dir(&dir).map_err(map)? {
                    let path = entry.map_err(map)?.path();
                    let file = win::open_path(&path, false).map_err(map)?;
                    match win::kind(&file).map_err(map)? {
                        win::FileKind::Directory => {
                            stack.push((path, Some(file), false, depth + 1))
                        }
                        win::FileKind::Regular { links: 1 } => {
                            drop(file);
                            fs::remove_file(path).map_err(map)?
                        }
                        win::FileKind::ReparsePoint => {
                            drop(file);
                            fs::remove_file(path).map_err(map)?
                        }
                        _ => return Err(StoreError::NotRegular),
                    }
                }
            }
            Ok(())
        }
    }
}
#[cfg(windows)]
pub use windows_store::{FolderBinding, FolderRoot, FolderStore, StoreError};
