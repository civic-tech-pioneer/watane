//! Checked relative paths and per-root quota accounting for a host-made folder (TECHNICAL 6.12).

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
#[derive(Default)]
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
    pub fn replacing(self, old_bytes: u64, new_bytes: u64, added_entries: u64) -> Result<Self, FolderError> {
        let bytes = self.bytes.checked_sub(old_bytes).and_then(|n| n.checked_add(new_bytes)).ok_or(FolderError::TooLarge)?;
        let entries = self.entries.checked_add(added_entries).ok_or(FolderError::TooLarge)?;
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
    if part.is_empty() || part.len() > 255 || part == "." || part == ".." ||
        part.ends_with([' ', '.']) || part.chars().any(|c| c.is_control() || c == '\\' || c == ':') {
        return false;
    }
    let stem = part.split('.').next().unwrap_or_default().to_uppercase();
    !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$" |
        "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" |
        "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9" |
        "COM¹" | "COM²" | "COM³" | "LPT¹" | "LPT²" | "LPT³")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_escape_and_windows_aliases() {
        for path in ["../x", "a//b", "/a", "a/", "a\\b", "a:b", "CON.txt", "com¹.bin", "x. ", "x\0y"] {
            assert_eq!(components(path, false), Err(FolderError::BadPath), "{path:?}");
        }
        assert_eq!(components("", true), Ok(vec![]));
        assert_eq!(components("one/two", false), Ok(vec!["one", "two"]));
    }

    #[test]
    fn total_root_quota_counts_replacement_and_entries() {
        let nearly_full = Usage { bytes: MAX_BYTES, entries: MAX_ENTRIES };
        assert_eq!(nearly_full.replacing(1, 2, 0), Err(FolderError::TooLarge));
        assert_eq!(nearly_full.replacing(1, 1, 1), Err(FolderError::TooLarge));
        assert_eq!(nearly_full.replacing(1, 1, 0), Ok(nearly_full));
        assert_eq!(Usage::default().replacing(0, (MAX_OPERATION_BYTES + 1) as u64, 1), Err(FolderError::TooLarge));
    }

    #[test]
    fn operation_limit_is_per_call() {
        let mut budget = OperationBudget::default();
        for _ in 0..MAX_OPERATIONS { budget.charge().unwrap(); }
        assert_eq!(budget.charge(), Err(FolderError::TooLarge));
    }
}
