//! Reading and writing the file.

use std::path::Path;
use std::time::SystemTime;
use std::{fs, io};

use toml_edit::DocumentMut;

use super::Settings;

/// When a file was last written and how long it is.
pub(super) type Stamp = Option<(SystemTime, u64)>;

pub(super) fn stamp(path: &Path) -> Stamp {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

pub(super) fn write(path: &Path, settings: &Settings) -> io::Result<()> {
    // Written through a link, as people who keep their settings elsewhere have.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let text = match fs::read_to_string(&path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => String::new(),
        text => text?,
    };
    let mut document = text
        .parse::<DocumentMut>()
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    settings.write(&mut document);
    let changed = document.to_string();
    if changed == text {
        return Ok(());
    }
    replace(&path, &changed)
}

pub(super) fn replace(path: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // Renamed into place, so nobody reads half of it.
    let partial = path.with_extension(format!("toml.{}", std::process::id()));
    fs::write(&partial, text)?;
    fs::rename(&partial, path)
}
