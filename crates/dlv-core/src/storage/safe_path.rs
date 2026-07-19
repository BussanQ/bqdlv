use std::{
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};

use thiserror::Error;
use tokio::fs;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Destination {
    pub root: PathBuf,
    pub temporary: PathBuf,
    pub final_path: PathBuf,
}

impl Destination {
    pub async fn prepare(
        root: impl AsRef<Path>,
        proposed_name: &str,
        task_id: Uuid,
    ) -> Result<Self, StorageError> {
        fs::create_dir_all(root.as_ref()).await?;
        let root = fs::canonicalize(root.as_ref()).await?;
        if !root.is_dir() {
            return Err(StorageError::InvalidRoot);
        }
        let name = safe_file_name(proposed_name)?;
        let final_path = choose_available_path(&root, &name).await?;
        let temporary = root.join(format!(".dlv-{task_id}.part"));
        ensure_inside(&root, &temporary)?;
        ensure_inside(&root, &final_path)?;
        Ok(Self {
            root,
            temporary,
            final_path,
        })
    }
}

pub fn safe_file_name(input: &str) -> Result<String, StorageError> {
    let trimmed = input.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return Err(StorageError::InvalidFileName);
    }
    if Path::new(trimmed)
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(StorageError::UnsafePath);
    }
    if trimmed.chars().any(|character| {
        character.is_control()
            || matches!(
                character,
                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            )
    }) {
        return Err(StorageError::InvalidFileName);
    }
    let stem = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .to_ascii_uppercase();
    if is_reserved_windows_name(&stem) {
        return Err(StorageError::ReservedFileName);
    }
    Ok(trimmed.to_owned())
}

pub async fn choose_available_path(root: &Path, name: &str) -> Result<PathBuf, StorageError> {
    let candidate = root.join(name);
    if fs::try_exists(&candidate).await? {
        let path = Path::new(name);
        let stem = path
            .file_stem()
            .and_then(OsStr::to_str)
            .unwrap_or("download");
        let extension = path.extension().and_then(OsStr::to_str);
        for index in 1..10_000 {
            let next_name = match extension {
                Some(extension) => format!("{stem} ({index}).{extension}"),
                None => format!("{stem} ({index})"),
            };
            let next = root.join(next_name);
            if !fs::try_exists(&next).await? {
                return Ok(next);
            }
        }
        return Err(StorageError::TooManyConflicts);
    }
    Ok(candidate)
}

fn ensure_inside(root: &Path, path: &Path) -> Result<(), StorageError> {
    if !path.starts_with(root) {
        return Err(StorageError::UnsafePath);
    }
    Ok(())
}

fn is_reserved_windows_name(stem: &str) -> bool {
    matches!(stem, "CON" | "PRN" | "AUX" | "NUL")
        || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|number| {
                matches!(number, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
            })
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("文件系统错误：{0}")]
    Io(#[from] std::io::Error),
    #[error("下载目录无效")]
    InvalidRoot,
    #[error("文件名无效")]
    InvalidFileName,
    #[error("Windows 保留设备名不能用作文件名")]
    ReservedFileName,
    #[error("目标路径可能逃逸下载目录")]
    UnsafePath,
    #[error("目标目录中存在过多同名文件")]
    TooManyConflicts,
    #[error("临时文件与最终文件必须位于同一目录")]
    CrossVolumeFinalization,
    #[error("下载完成路径无效")]
    InvalidFinalizationPath,
    #[error("下载文件大小不一致，期望 {expected} 字节，实际 {actual} 字节")]
    SizeMismatch { expected: u64, actual: u64 },
}

#[cfg(test)]
mod tests {
    use super::safe_file_name;

    #[test]
    fn rejects_traversal_and_windows_devices() {
        assert!(safe_file_name("../secret.txt").is_err());
        assert!(safe_file_name("CON.txt").is_err());
        assert!(safe_file_name("folder\\file.txt").is_err());
    }

    #[test]
    fn accepts_regular_file_names() {
        assert_eq!(
            safe_file_name("archive.tar.zst").unwrap(),
            "archive.tar.zst"
        );
    }
}
