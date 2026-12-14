//! Stores original PDFs by content hash and records their metadata in SQLite.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use domain::ids::PaperId;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use thiserror::Error;

use crate::db::{Db, StoreError};

const DEFAULT_MAX_FILE_BYTES: u64 = 50_000_000;
const MAX_DISPLAY_CHARS: usize = 200;

/// A PDF could not be stored or removed.
#[derive(Debug, Error)]
pub enum FileStoreError {
    /// The supplied digest is not a lowercase SHA-256 hex string.
    #[error("PDF digest must be 64 lowercase hexadecimal characters")]
    InvalidDigest,
    /// The file exceeds the configured storage limit.
    #[error("PDF exceeds the {max_bytes}-byte limit")]
    TooLarge {
        /// The maximum accepted file size in bytes.
        max_bytes: u64,
    },
    /// The temporary file length differs from the streaming byte count.
    #[error("temporary PDF has {actual} bytes, expected {expected}")]
    SizeMismatch {
        /// The streaming byte count.
        expected: u64,
        /// The on-disk file size.
        actual: u64,
    },
    /// A filesystem operation failed.
    #[error("PDF filesystem operation failed: {0}")]
    Io(#[from] io::Error),
    /// The file metadata could not be read or written.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Initial display title derived from the sanitized upload filename.
pub fn provisional_title(name: &str) -> &str {
    name.rsplit_once('.')
        .filter(|(stem, ext)| !stem.trim().is_empty() && ext.eq_ignore_ascii_case("pdf"))
        .map_or(name, |(stem, _)| stem)
}

/// The stored original PDF for one paper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperFile {
    /// The paper that owns this file record.
    pub paper_id: PaperId,
    /// The generated hash-based filename within the file directory.
    pub stored_name: String,
    /// The sanitized upload filename for display.
    pub original_name: String,
    /// The recorded size of the PDF in bytes.
    pub size_bytes: u64,
}

/// Manages PDF files in `<data_dir>/files/` and their database records.
#[derive(Debug, Clone)]
pub struct FileStore {
    db: Db,
    files_dir: PathBuf,
    max_file_bytes: u64,
}

impl FileStore {
    /// Uses the supplied `files` directory and the default 50 MB limit.
    #[must_use]
    pub fn new(db: Db, files_dir: PathBuf) -> Self {
        Self {
            db,
            files_dir,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
        }
    }

    /// Applies a configured byte limit, bounded by SQLite's integer range.
    #[must_use]
    pub fn with_max_file_bytes(mut self, max_file_bytes: u64) -> Self {
        self.max_file_bytes = max_file_bytes.min(i64::MAX.unsigned_abs());
        self
    }

    /// Moves a closed, separately staged PDF into storage and records its metadata.
    ///
    /// The caller computes the digest and byte count while streaming. An existing
    /// file for the digest is reused. A cross-filesystem rename falls back to
    /// copying the PDF and removing the temporary file.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid digest, an oversized or mismatched file,
    /// a filesystem failure, or a failure to insert the file record.
    pub async fn store_file(
        &self,
        paper: PaperId,
        temp_path: &Path,
        sha256_hex: &str,
        original_name: &str,
        size_bytes: u64,
    ) -> Result<PaperFile, FileStoreError> {
        if !is_digest(sha256_hex) {
            return Err(FileStoreError::InvalidDigest);
        }
        let stored_size = i64::try_from(size_bytes)
            .ok()
            .filter(|_| size_bytes <= self.max_file_bytes)
            .ok_or(FileStoreError::TooLarge {
                max_bytes: self.max_file_bytes,
            })?;
        let file = PaperFile {
            paper_id: paper,
            stored_name: format!("{sha256_hex}.pdf"),
            original_name: sanitize_display_name(original_name),
            size_bytes,
        };
        let files_dir = self.files_dir.clone();
        let temp_path = temp_path.to_owned();
        self.db
            .call(move |db| {
                // The write lock serializes file placement with reference changes.
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let stored_path = files_dir.join(&file.stored_name);
                let placed = match place_file(&temp_path, &stored_path, &files_dir, size_bytes) {
                    Ok(placed) => placed,
                    Err(error) => return Ok(Err(error)),
                };
                // Keep the transaction alive during cleanup if the insert or commit fails.
                let insert = transaction
                    .execute(
                        "INSERT INTO paper_file (paper_id, stored_name, original_name, size_bytes)
                         VALUES (?1, ?2, ?3, ?4)",
                        params![
                            paper.get(),
                            file.stored_name,
                            file.original_name,
                            stored_size
                        ],
                    )
                    .and_then(|_| transaction.execute_batch("COMMIT"));
                if let Err(error) = insert {
                    if placed {
                        cleanup_new_file(&stored_path);
                    }
                    return Err(error.into());
                }
                Ok(Ok(file))
            })
            .await?
    }

    /// Resolves a paper's stored PDF path, if it has a file record.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for an invalid stored filename or an error
    /// if SQLite cannot read the record.
    pub async fn path_for(&self, paper: PaperId) -> Result<Option<PathBuf>, StoreError> {
        let files_dir = self.files_dir.clone();
        self.db
            .call(move |db| Ok(stored_name_for(db, paper)?.map(|name| files_dir.join(name))))
            .await
    }

    /// Removes a paper's file record and removes the PDF after its last reference.
    ///
    /// A missing record or a missing file counts as already removed.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid stored filename, a filesystem failure, or
    /// a failure to read or delete the file record.
    pub async fn delete_for_paper(&self, paper: PaperId) -> Result<(), FileStoreError> {
        let files_dir = self.files_dir.clone();
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let Some(name) = stored_name_for(&transaction, paper)? else {
                    return Ok(Ok(()));
                };
                transaction.execute("DELETE FROM paper_file WHERE paper_id = ?1", [paper.get()])?;
                let shared: bool = transaction.query_row(
                    "SELECT EXISTS (SELECT 1 FROM paper_file WHERE stored_name = ?1)",
                    [&name],
                    |row| row.get(0),
                )?;
                if !shared && let Err(error) = remove_file_if_present(&files_dir.join(name)) {
                    return Ok(Err(error.into()));
                }
                transaction.commit()?;
                Ok(Ok(()))
            })
            .await?
    }
}

/// Sanitizes the final component of an upload filename for display.
#[must_use]
pub fn sanitize_display_name(original_name: &str) -> String {
    let basename = original_name.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut name: String = basename
        .chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        .skip_while(|ch| matches!(ch, ' ' | '.'))
        .take(MAX_DISPLAY_CHARS)
        .collect();
    name.truncate(name.trim_end_matches([' ', '.']).len());
    if name.is_empty() {
        return "document.pdf".to_owned();
    }
    name
}

fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn stored_name_for(db: &Connection, paper: PaperId) -> Result<Option<String>, StoreError> {
    let corrupt = || StoreError::Corrupt {
        what: "invalid stored PDF filename".to_owned(),
    };
    let name: Option<String> = db
        .query_row(
            "SELECT stored_name FROM paper_file WHERE paper_id = ?1",
            [paper.get()],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| match error {
            rusqlite::Error::FromSqlConversionFailure(..)
            | rusqlite::Error::InvalidColumnType(..) => corrupt(),
            error => error.into(),
        })?;
    if let Some(name) = &name
        && !name.strip_suffix(".pdf").is_some_and(is_digest)
    {
        return Err(corrupt());
    }
    Ok(name)
}

// Returns whether this call installed a new file that needs cleanup on SQL failure.
fn place_file(
    temp_path: &Path,
    stored_path: &Path,
    files_dir: &Path,
    size_bytes: u64,
) -> Result<bool, FileStoreError> {
    let metadata = fs::symlink_metadata(temp_path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "temporary PDF is not a regular file",
        )
        .into());
    }
    if metadata.len() != size_bytes {
        return Err(FileStoreError::SizeMismatch {
            expected: size_bytes,
            actual: metadata.len(),
        });
    }
    fs::create_dir_all(files_dir)?;
    match fs::symlink_metadata(stored_path) {
        Ok(metadata) if metadata.is_file() => {
            fs::remove_file(temp_path)?;
            return Ok(false);
        }
        Ok(_) => {
            return Err(io::Error::new(
                ErrorKind::AlreadyExists,
                "stored PDF path is not a regular file",
            )
            .into());
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    match fs::rename(temp_path, stored_path) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::CrossesDevices => {
            copy_then_remove(temp_path, stored_path)?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(true)
}

fn copy_then_remove(temp_path: &Path, stored_path: &Path) -> io::Result<()> {
    let mut source = File::open(temp_path)?;
    let mut destination = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(stored_path)?;
    let copied = io::copy(&mut source, &mut destination);
    drop(source);
    drop(destination);
    let moved = copied.and_then(|_| fs::remove_file(temp_path));
    if moved.is_err() {
        cleanup_new_file(stored_path);
    }
    moved
}

fn remove_file_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => {
            tracing::debug!(?path, "stored PDF already missing");
            Ok(())
        }
        result => result,
    }
}

fn cleanup_new_file(path: &Path) {
    if let Err(error) = remove_file_if_present(path) {
        tracing::warn!(?path, %error, "could not clean up newly placed PDF");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timestamp;
    use time::OffsetDateTime;

    const HASH: &str = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
    const PDF: &[u8; 9] = b"%PDF-1.7\n";
    const SIZE: u64 = 9;
    const PAPER: PaperId = PaperId::new(1);
    const OTHER_PAPER: PaperId = PaperId::new(2);
    type TestResult = Result<(), Box<dyn std::error::Error>>;

    async fn setup() -> Result<(tempfile::TempDir, FileStore), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let db = Db::open_in_memory()?;
        db.call(|db| {
            let at = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
            db.execute(
                "INSERT INTO paper (id, title, status, metadata_source, created_at, updated_at)
                 VALUES (?1, 'First paper', 'processing', 'pdf', ?3, ?3),
                        (?2, 'Second paper', 'processing', 'pdf', ?3, ?3)",
                params![PAPER.get(), OTHER_PAPER.get(), at],
            )?;
            Ok(())
        })
        .await?;
        let store = FileStore::new(db, root.path().join("files"));
        Ok((root, store))
    }

    fn stage(root: &Path, name: &str) -> io::Result<PathBuf> {
        let path = root.join(name);
        fs::write(&path, PDF)?;
        Ok(path)
    }

    #[test]
    fn display_names_are_sanitized_and_bounded() {
        for (original, expected) in [
            ("../../etc/passwd", "passwd"),
            (r"C:\x\a.pdf", "a.pdf"),
            (r"C:/x\ b.pdf. ", "b.pdf"),
            ("a\u{0}b.pdf", "ab.pdf"),
            (" .<a>:\"|?*\n.pdf. ", "a.pdf"),
            ("con.pdf", "con.pdf"),
            ("", "document.pdf"),
            (" . . ", "document.pdf"),
            ("dir/", "document.pdf"),
        ] {
            assert_eq!(sanitize_display_name(original), expected, "{original:?}");
        }
        assert_eq!(sanitize_display_name(&"界".repeat(220)), "界".repeat(200));
        let prefix = "a".repeat(199);
        assert_eq!(sanitize_display_name(&format!("{prefix}.pdf")), prefix);
    }

    #[tokio::test]
    async fn store_moves_pdf_and_records_metadata() -> TestResult {
        let (root, store) = setup().await?;
        let temp = stage(root.path(), "upload.tmp")?;
        let store = store.with_max_file_bytes(SIZE);
        let file = store
            .store_file(PAPER, &temp, HASH, r"C:\elsewhere\my?paper.pdf", SIZE)
            .await?;
        let stored_name = format!("{HASH}.pdf");
        assert_eq!(
            file,
            PaperFile {
                paper_id: PAPER,
                stored_name: stored_name.clone(),
                original_name: "mypaper.pdf".into(),
                size_bytes: SIZE,
            }
        );
        let path = root.path().join("files").join(&stored_name);
        assert!(!temp.exists());
        assert_eq!(fs::read(&path)?, PDF);
        assert_eq!(store.path_for(PAPER).await?, Some(path));
        let persisted: (String, String, i64) = store
            .db
            .call(|db| {
                Ok(db.query_row(
                    "SELECT stored_name, original_name, size_bytes FROM paper_file WHERE paper_id = ?1",
                    [PAPER.get()],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )?)
            })
            .await?;
        assert_eq!(
            persisted,
            (stored_name, "mypaper.pdf".into(), i64::try_from(SIZE)?)
        );
        Ok(())
    }

    #[tokio::test]
    async fn duplicate_digest_keeps_existing_file_until_last_reference_is_removed() -> TestResult {
        let (root, store) = setup().await?;
        let first = stage(root.path(), "first.tmp")?;
        let second = root.path().join("second.tmp");
        // Use distinguishable bytes under the same supplied digest to detect replacement.
        fs::write(&second, b"%PDF-1.6\n")?;
        store
            .store_file(PAPER, &first, HASH, "first.pdf", SIZE)
            .await?;
        store
            .store_file(OTHER_PAPER, &second, HASH, "second.pdf", SIZE)
            .await?;
        assert!(!second.exists());
        let path = root.path().join("files").join(format!("{HASH}.pdf"));
        assert_eq!(fs::read(&path)?, PDF);
        assert_eq!(fs::read_dir(&store.files_dir)?.count(), 1);

        store.delete_for_paper(PAPER).await?;
        assert_eq!(store.path_for(PAPER).await?, None);
        assert_eq!(store.path_for(OTHER_PAPER).await?, Some(path.clone()));
        assert!(path.is_file());

        store.delete_for_paper(OTHER_PAPER).await?;
        assert_eq!(store.path_for(OTHER_PAPER).await?, None);
        assert!(!path.exists());
        store.delete_for_paper(OTHER_PAPER).await?;
        Ok(())
    }

    #[tokio::test]
    async fn invalid_hash_is_rejected_before_touching_files() -> TestResult {
        let (root, store) = setup().await?;
        let temp = stage(root.path(), "upload.tmp")?;
        for digest in ["../outside", "", &HASH.to_uppercase(), &"g".repeat(64)] {
            let result = store
                .store_file(PAPER, &temp, digest, "paper.pdf", SIZE)
                .await;
            assert!(matches!(result, Err(FileStoreError::InvalidDigest)));
        }
        assert!(temp.exists());
        assert!(!store.files_dir.exists());
        assert_eq!(store.path_for(PAPER).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn oversized_and_mismatched_sizes_are_rejected() -> TestResult {
        let (root, store) = setup().await?;
        let temp = stage(root.path(), "upload.tmp")?;
        let oversized = store
            .store_file(PAPER, &temp, HASH, "paper.pdf", DEFAULT_MAX_FILE_BYTES + 1)
            .await;
        assert!(matches!(
            oversized,
            Err(FileStoreError::TooLarge {
                max_bytes: DEFAULT_MAX_FILE_BYTES
            })
        ));
        let mismatch = store
            .store_file(PAPER, &temp, HASH, "paper.pdf", SIZE - 1)
            .await;
        assert!(matches!(
            mismatch,
            Err(FileStoreError::SizeMismatch { actual: SIZE, .. })
        ));
        assert!(temp.exists());
        assert!(!store.files_dir.exists());
        assert_eq!(store.path_for(PAPER).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn path_and_delete_reject_corrupt_stored_names() -> TestResult {
        let (root, store) = setup().await?;
        let outside = stage(root.path(), "x.pdf")?;
        fs::create_dir(&store.files_dir)?;
        store
            .db
            .call(|db| {
                db.pragma_update(None, "ignore_check_constraints", true)?;
                db.execute(
                    "INSERT INTO paper_file (paper_id, stored_name, original_name, size_bytes)
                 VALUES (?1, '../x.pdf', 'paper.pdf', 9)",
                    [PAPER.get()],
                )?;
                db.pragma_update(None, "ignore_check_constraints", false)?;
                Ok(())
            })
            .await?;
        assert!(matches!(
            store.path_for(PAPER).await,
            Err(StoreError::Corrupt { .. })
        ));
        assert!(matches!(
            store.delete_for_paper(PAPER).await,
            Err(FileStoreError::Store(StoreError::Corrupt { .. }))
        ));
        assert!(outside.is_file());
        Ok(())
    }

    #[tokio::test]
    async fn delete_with_missing_file_removes_record() -> TestResult {
        let (root, store) = setup().await?;
        let temp = stage(root.path(), "upload.tmp")?;
        let file = store
            .store_file(PAPER, &temp, HASH, "paper.pdf", SIZE)
            .await?;
        fs::remove_file(store.files_dir.join(file.stored_name))?;
        store.delete_for_paper(PAPER).await?;
        assert_eq!(store.path_for(PAPER).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn failed_file_removal_leaves_record_for_retry() -> TestResult {
        let (root, store) = setup().await?;
        let temp = stage(root.path(), "upload.tmp")?;
        let file = store
            .store_file(PAPER, &temp, HASH, "paper.pdf", SIZE)
            .await?;
        let path = store.files_dir.join(file.stored_name);
        fs::remove_file(&path)?;
        fs::create_dir(&path)?;
        assert!(matches!(
            store.delete_for_paper(PAPER).await,
            Err(FileStoreError::Io(_))
        ));
        assert_eq!(store.path_for(PAPER).await?, Some(path.clone()));
        fs::remove_dir(&path)?;
        store.delete_for_paper(PAPER).await?;
        assert_eq!(store.path_for(PAPER).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn failed_insert_removes_new_file_but_keeps_preexisting_pdf() -> TestResult {
        let (root, store) = setup().await?;
        let missing = PaperId::new(999);
        let temp = stage(root.path(), "upload.tmp")?;
        let path = store.files_dir.join(format!("{HASH}.pdf"));
        let first_failure = store
            .store_file(missing, &temp, HASH, "paper.pdf", SIZE)
            .await;
        assert!(matches!(
            first_failure,
            Err(FileStoreError::Store(StoreError::Sqlite(_)))
        ));
        assert!(!path.exists());
        assert!(!temp.exists());

        let temp = stage(root.path(), "upload.tmp")?;
        store
            .store_file(PAPER, &temp, HASH, "paper.pdf", SIZE)
            .await?;
        let temp = stage(root.path(), "duplicate.tmp")?;
        let second_failure = store
            .store_file(missing, &temp, HASH, "paper.pdf", SIZE)
            .await;
        assert!(matches!(
            second_failure,
            Err(FileStoreError::Store(StoreError::Sqlite(_)))
        ));
        assert!(!temp.exists());
        assert_eq!(fs::read(path)?, PDF);
        Ok(())
    }

    #[test]
    fn cross_device_copy_preserves_bytes_and_consumes_temp_file() -> TestResult {
        let root = tempfile::tempdir()?;
        let source = stage(root.path(), "upload.tmp")?;
        let destination = root.path().join("stored.pdf");
        copy_then_remove(&source, &destination)?;
        assert!(!source.exists());
        assert_eq!(fs::read(destination)?, PDF);
        Ok(())
    }
}
