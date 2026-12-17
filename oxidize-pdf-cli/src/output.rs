use anyhow::{bail, Context, Result};
use oxidize_pdf::Document;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

pub fn with_new_output<T>(output: &Path, write: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    match fs::symlink_metadata(output) {
        Ok(_) => bail!("output already exists: {}", output.display()),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| format!("cannot inspect {}", output.display()))
        }
    }
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = tempfile::NamedTempFile::new_in(parent)
        .with_context(|| format!("cannot prepare output in {}", parent.display()))?
        .into_temp_path();
    let result = write(&temporary)?;
    fs::OpenOptions::new()
        .write(true)
        .open(&temporary)
        .and_then(|file| file.sync_all())
        .with_context(|| format!("cannot sync output for {}", output.display()))?;
    temporary.persist_noclobber(output).with_context(|| {
        format!(
            "output already exists or cannot be published: {}",
            output.display()
        )
    })?;
    Ok(result)
}

pub fn with_new_directory<T>(output: &Path, write: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    match fs::symlink_metadata(output) {
        Ok(_) => bail!("output already exists: {}", output.display()),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| format!("cannot inspect {}", output.display()))
        }
    }
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let staging = tempfile::Builder::new()
        .prefix(".oxidizePdf-split-")
        .tempdir_in(parent)
        .with_context(|| format!("cannot prepare output in {}", parent.display()))?;
    let result = write(staging.path())?;
    publish_directory_noclobber(staging.path(), output)
        .with_context(|| format!("cannot publish output directory {}", output.display()))?;
    Ok(result)
}

#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos",
    target_os = "redox"
))]
fn publish_directory_noclobber(source: &Path, output: &Path) -> std::io::Result<()> {
    rustix::fs::renameat_with(
        rustix::fs::CWD,
        source,
        rustix::fs::CWD,
        output,
        rustix::fs::RenameFlags::NOREPLACE,
    )
    .map_err(Into::into)
}

#[cfg(windows)]
fn publish_directory_noclobber(source: &Path, output: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};

    let source_wide: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let output_wide: Vec<u16> = output.as_os_str().encode_wide().chain(Some(0)).collect();
    // Omit MOVEFILE_REPLACE_EXISTING: an existing destination must fail.
    // SAFETY: both UTF-16 paths are NUL-terminated and remain alive for the call.
    let moved = unsafe {
        MoveFileExW(
            source_wide.as_ptr(),
            output_wide.as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "watchos",
    target_os = "visionos",
    target_os = "redox"
)))]
fn publish_directory_noclobber(_source: &Path, _output: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        ErrorKind::Unsupported,
        "atomic no-replace directory publication is unavailable on this platform",
    ))
}

pub fn save_new_pdf(document: &mut Document, output: &Path) -> Result<()> {
    with_new_output(output, |temporary| {
        document
            .save(temporary)
            .with_context(|| format!("cannot write PDF for {}", output.display()))
    })
}

pub fn save_new_bytes(text: &str, output: &Path) -> Result<()> {
    with_new_output(output, |temporary| {
        fs::write(temporary, text)
            .with_context(|| format!("cannot write output for {}", output.display()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_directory_does_not_replace_a_competing_destination() {
        let parent = tempfile::tempdir().unwrap();
        let output = parent.path().join("output");
        let error = with_new_directory(&output, |staging| {
            fs::write(staging.join("staged.pdf"), b"new")?;
            fs::create_dir(&output)?;
            Ok(())
        })
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("cannot publish output directory"));
        assert!(output.is_dir());
        assert_eq!(fs::read_dir(&output).unwrap().count(), 0);
    }
}
