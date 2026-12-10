use std::{fs, io::Write, path::Path};

use crate::AppResult;

/// Writes `<path>.tmp`, flushes it to disk, then renames it over `path`: a crash never leaves half a file.
/// Creates the parent folder.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)?;
    Ok(())
}
