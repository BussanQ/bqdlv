use std::path::{Path, PathBuf};

use tokio::fs;

use super::{StorageError, choose_available_path};

pub async fn finalize_download(
    temporary_path: &Path,
    desired_final_path: &Path,
    expected_size: Option<u64>,
) -> Result<PathBuf, StorageError> {
    let temporary_parent = temporary_path
        .parent()
        .ok_or(StorageError::InvalidFinalizationPath)?;
    let final_parent = desired_final_path
        .parent()
        .ok_or(StorageError::InvalidFinalizationPath)?;
    if temporary_parent != final_parent {
        return Err(StorageError::CrossVolumeFinalization);
    }

    let metadata = fs::metadata(temporary_path).await?;
    if !metadata.is_file() {
        return Err(StorageError::InvalidFinalizationPath);
    }
    if let Some(expected) = expected_size
        && metadata.len() != expected
    {
        return Err(StorageError::SizeMismatch {
            expected,
            actual: metadata.len(),
        });
    }

    let desired_name = desired_final_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(StorageError::InvalidFinalizationPath)?;
    let final_path = choose_available_path(final_parent, desired_name).await?;
    fs::rename(temporary_path, &final_path).await?;
    Ok(final_path)
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;
    use tokio::fs;

    use super::finalize_download;

    #[tokio::test]
    async fn preserves_existing_file_and_chooses_a_new_name() {
        let directory = tempdir().unwrap();
        let temporary = directory.path().join(".dlv-task.part");
        let desired = directory.path().join("archive.bin");
        fs::write(&temporary, b"new").await.unwrap();
        fs::write(&desired, b"existing").await.unwrap();

        let finalized = finalize_download(&temporary, &desired, Some(3))
            .await
            .unwrap();

        assert_eq!(finalized.file_name().unwrap(), "archive (1).bin");
        assert_eq!(fs::read(&desired).await.unwrap(), b"existing");
        assert_eq!(fs::read(finalized).await.unwrap(), b"new");
    }

    #[tokio::test]
    async fn refuses_an_unexpected_file_size() {
        let directory = tempdir().unwrap();
        let temporary = directory.path().join(".dlv-task.part");
        let desired = directory.path().join("archive.bin");
        fs::write(&temporary, b"short").await.unwrap();

        assert!(
            finalize_download(&temporary, &desired, Some(10))
                .await
                .is_err()
        );
        assert!(fs::try_exists(&temporary).await.unwrap());
    }
}
