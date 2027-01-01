use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::EmbeddingsError;

const MODEL_DOWNLOAD_BASE: &str = "https://huggingface.co";

/// Per-file validation cap. WebKit's transfer size monitoring is sampled;
/// this is not a pre-write disk quota. Largest legitimate file is ≈ 90 MB.
pub const MODEL_MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

// Security-critical: every downloaded model file is verified against these
// pinned values. Before changing them, read
// docs/architecture/security/embedding_model_trust.md.
const DEFAULT_MODEL_REPO: &str = "Qdrant/all-MiniLM-L6-v2-onnx";
const MODEL_REVISION: &str = "5f1b8cd78bc4fb444dd171e59b18f3a3af89a079";
const MODEL_FILES: &[(&str, &str)] = &[
    (
        "model.onnx",
        "bbd7b466f6d58e646fdc2bd5fd67b2f5e93c0b687011bd4548c420f7bd46f0c5",
    ),
    (
        "tokenizer.json",
        "da0e79933b9ed51798a3ae27893d3c5fa4a201126cef75586296df9b4d2c62a0",
    ),
    (
        "config.json",
        "1b4d8e2a3988377ed8b519a31d8d31025a25f1c5f8606998e8014111438efcd7",
    ),
    (
        "special_tokens_map.json",
        "5d5b662e421ea9fac075174bb0688ee0d9431699900b90662acd44b2a350503a",
    ),
    (
        "tokenizer_config.json",
        "bd2e06a5b20fd1b13ca988bedc8763d332d242381b4fbc98f8fead4524158f79",
    ),
];

/// Returns the platform-appropriate directory for storing downloaded models.
/// e.g. ~/Library/Application Support/xaga/models on macOS.
fn default_model_dir() -> PathBuf {
    crate::fs::default_library()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("models")
        .join(DEFAULT_MODEL_REPO.replace('/', "--"))
}

/// Returns true if all required model files are present in `model_dir`.
fn model_files_present(model_dir: &Path) -> bool {
    MODEL_FILES
        .iter()
        .all(|(name, _)| model_dir.join(name).is_file())
}

/// One file from the compiled model manifest. Remote names never construct it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelFile {
    name: &'static str,
    sha256: &'static str,
}

pub fn model_download_files() -> impl Iterator<Item = ModelFile> {
    MODEL_FILES
        .iter()
        .map(|&(name, sha256)| ModelFile { name, sha256 })
}

impl ModelFile {
    pub fn name(self) -> &'static str {
        self.name
    }

    pub fn download_url(self) -> String {
        format!(
            "{MODEL_DOWNLOAD_BASE}/{DEFAULT_MODEL_REPO}/resolve/{MODEL_REVISION}/{}",
            self.name
        )
    }

    /// Incremental verification: model downloads never need a whole-file buffer.
    pub fn validate_download(self, path: &Path) -> Result<(), EmbeddingsError> {
        use sha2::Digest;
        use std::io::Read;
        let metadata = std::fs::symlink_metadata(path)?;
        if !metadata.is_file() || metadata.len() > MODEL_MAX_FILE_BYTES {
            return Err(EmbeddingsError::ModelDownload(format!(
                "{}: invalid file or exceeds byte limit",
                self.name
            )));
        }
        let mut source = std::fs::File::open(path)?.take(MODEL_MAX_FILE_BYTES + 1);
        let mut hash = sha2::Sha256::new();
        let count = std::io::copy(&mut source, &mut hash)?;
        if count > MODEL_MAX_FILE_BYTES {
            return Err(EmbeddingsError::ModelDownload(format!(
                "{}: exceeds byte limit",
                self.name
            )));
        }
        validate_checksum(self.name, self.sha256, &hex::encode(hash.finalize()))
    }
}

/// A complete model set staged on the destination filesystem. The caller holds
/// the account lease until commit or drop; abandonment removes all staged files.
pub struct ModelInstallation {
    directory: tempfile::TempDir,
    model_dir: PathBuf,
    manifest: &'static [(&'static str, &'static str)],
}

impl ModelInstallation {
    pub fn new() -> Result<Self, EmbeddingsError> {
        Self::at(default_model_dir(), MODEL_FILES)
    }

    fn at(
        model_dir: PathBuf,
        manifest: &'static [(&'static str, &'static str)],
    ) -> Result<Self, EmbeddingsError> {
        let parent = model_dir.parent().ok_or_else(|| {
            EmbeddingsError::ModelDownload("model directory has no parent".into())
        })?;
        std::fs::create_dir_all(parent)?;
        let directory = tempfile::Builder::new()
            .prefix(".model-install-")
            .tempdir_in(parent)?;
        Ok(Self {
            directory,
            model_dir,
            manifest,
        })
    }

    pub fn accept_file(&mut self, file: ModelFile, source: &Path) -> Result<(), EmbeddingsError> {
        if !self.manifest.contains(&(file.name, file.sha256)) {
            return Err(EmbeddingsError::ModelDownload(
                "file is outside the model manifest".into(),
            ));
        }
        file.validate_download(source)?;
        std::fs::copy(source, self.directory.path().join(file.name))?;
        Ok(())
    }

    pub fn commit(self) -> Result<(), EmbeddingsError> {
        // Revalidate the complete copied set before the installation can change.
        for &(name, sha256) in self.manifest {
            ModelFile { name, sha256 }.validate_download(&self.directory.path().join(name))?;
        }
        // Another holder may have installed the model before this attempt acquired
        // its account right. Never replace an existing complete installation.
        if self
            .manifest
            .iter()
            .all(|(name, _)| self.model_dir.join(name).is_file())
        {
            return Ok(());
        }
        crate::fs::replace_dir_atomic(self.directory.path(), &self.model_dir)?;
        Ok(())
    }
}

/// Local-only availability check, including immediately after acquiring a lease.
pub fn model_present() -> bool {
    model_files_present(&default_model_dir())
}

/// Compares a downloaded file's digest against its manifest entry. A mismatch
/// refuses installation — the caller's error path deletes the staging dir, so
/// unverified bytes never reach the model dir.
fn validate_checksum(
    filename: &str,
    expected_sha256: &str,
    digest_hex: &str,
) -> Result<(), EmbeddingsError> {
    validate_checksum_value(filename, expected_sha256, digest_hex).map_err(|message| {
        EmbeddingsError::ModelDownload(format!("{message} — refusing to install"))
    })
}

/// Shared checksum comparison for download-time and load-time verification. The
/// caller owns the operation-specific error variant and refusal wording.
fn validate_checksum_value(
    filename: &str,
    expected_sha256: &str,
    digest_hex: &str,
) -> Result<(), String> {
    if digest_hex == expected_sha256 {
        return Ok(());
    }
    Err(format!(
        "{filename}: checksum mismatch (expected {expected_sha256}, got {digest_hex})"
    ))
}

/// Reads each manifest file once, verifies those exact bytes, and returns them
/// for the model constructor. Verification failure leaves every installed file
/// untouched; recovery is deliberately outside the load path.
fn read_verified_model_files(
    model_dir: &Path,
    manifest: &[(&str, &str)],
) -> Result<std::collections::HashMap<String, Vec<u8>>, EmbeddingsError> {
    use sha2::Digest;

    let mut files = std::collections::HashMap::with_capacity(manifest.len());
    for &(name, expected_sha256) in manifest {
        let bytes = std::fs::read(model_dir.join(name))
            .map_err(|e| EmbeddingsError::Model(format!("{name}: {e}")))?;
        let digest = hex::encode(sha2::Sha256::digest(&bytes));
        validate_checksum_value(name, expected_sha256, &digest).map_err(|detail| {
            EmbeddingsError::InvalidModelFile {
                filename: name.to_owned(),
                detail,
            }
        })?;
        files.insert(name.to_owned(), bytes);
    }
    Ok(files)
}

/// Reverify the installed file under the caller's account-wide resource right.
pub async fn delete_invalid_model_file(filename: String) -> Result<bool, EmbeddingsError> {
    tokio::task::spawn_blocking(move || {
        delete_invalid_file(&default_model_dir(), MODEL_FILES, &filename)
    })
    .await
    .map_err(|error| EmbeddingsError::Model(error.to_string()))?
}

fn delete_invalid_file(
    directory: &Path,
    manifest: &[(&str, &str)],
    filename: &str,
) -> Result<bool, EmbeddingsError> {
    let Some(entry) = manifest.iter().find(|(name, _)| *name == filename) else {
        return Err(EmbeddingsError::Model(
            "file is outside the model manifest".into(),
        ));
    };
    match read_verified_model_files(directory, std::slice::from_ref(entry)) {
        Err(EmbeddingsError::InvalidModelFile { .. }) => {
            std::fs::remove_file(directory.join(filename))?;
            Ok(true)
        }
        result => result.map(|_| false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_MANIFEST: &[(&str, &str)] = &[
        (
            "first",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            "second",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        ),
    ];
    fn test_installation(root: &Path) -> ModelInstallation {
        ModelInstallation::at(root.join("installed"), TEST_MANIFEST).unwrap()
    }
    fn supply(installation: &mut ModelInstallation, root: &Path, name: &str, bytes: &[u8]) {
        let source = root.join("source");
        std::fs::write(&source, bytes).unwrap();
        let &(name, sha256) = TEST_MANIFEST
            .iter()
            .find(|(entry, _)| *entry == name)
            .unwrap();
        installation
            .accept_file(ModelFile { name, sha256 }, &source)
            .unwrap();
    }
    #[test]
    fn installs_only_a_complete_verified_set_and_cleans_staging() {
        let root = tempfile::tempdir().unwrap();
        let mut installation = test_installation(root.path());
        let staging = installation.directory.path().to_owned();
        supply(&mut installation, root.path(), "first", b"abc");
        supply(&mut installation, root.path(), "second", b"");
        installation.commit().unwrap();
        assert!(!staging.exists());
        assert_eq!(
            std::fs::read(root.path().join("installed/first")).unwrap(),
            b"abc"
        );
        assert_eq!(
            std::fs::read(root.path().join("installed/second")).unwrap(),
            b""
        );
    }
    #[test]
    fn rejection_interruption_and_incomplete_sets_preserve_installations() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("installed")).unwrap();
        std::fs::write(root.path().join("installed/first"), b"previous model").unwrap();
        for tamper in [false, true] {
            let mut installation = test_installation(root.path());
            let staging = installation.directory.path().to_owned();
            supply(&mut installation, root.path(), "first", b"abc");
            if tamper {
                supply(&mut installation, root.path(), "second", b"");
                std::fs::write(installation.directory.path().join("first"), b"changed").unwrap();
            }
            assert!(installation.commit().is_err());
            assert!(!staging.exists());
            assert_eq!(
                std::fs::read(root.path().join("installed/first")).unwrap(),
                b"previous model"
            );
        }
        let mut installation = test_installation(root.path());
        let staging = installation.directory.path().to_owned();
        supply(&mut installation, root.path(), "first", b"abc");
        drop(installation);
        assert!(!staging.exists());
        let source = root.path().join("bad");
        std::fs::write(&source, b"unverified").unwrap();
        let mut installation = test_installation(root.path());
        assert!(
            installation
                .accept_file(
                    ModelFile {
                        name: TEST_MANIFEST[0].0,
                        sha256: TEST_MANIFEST[0].1
                    },
                    &source
                )
                .is_err()
        );
        assert_eq!(
            std::fs::read(root.path().join("installed/first")).unwrap(),
            b"previous model"
        );
    }
    #[test]
    fn a_complete_existing_installation_is_not_replaced() {
        let root = tempfile::tempdir().unwrap();
        let mut first = test_installation(root.path());
        supply(&mut first, root.path(), "first", b"abc");
        supply(&mut first, root.path(), "second", b"");
        first.commit().unwrap();
        let marker = root.path().join("installed/retained");
        std::fs::write(&marker, b"previous installation").unwrap();
        let mut retry = test_installation(root.path());
        supply(&mut retry, root.path(), "first", b"abc");
        supply(&mut retry, root.path(), "second", b"");
        retry.commit().unwrap();
        assert!(marker.exists());

        let bad = root.path().join("rejected");
        std::fs::write(&bad, b"unverified replacement").unwrap();
        let mut failed = test_installation(root.path());
        assert!(
            failed
                .accept_file(
                    ModelFile {
                        name: TEST_MANIFEST[0].0,
                        sha256: TEST_MANIFEST[0].1
                    },
                    &bad
                )
                .is_err()
        );
        drop(failed);
        assert_eq!(
            std::fs::read(root.path().join("installed/first")).unwrap(),
            b"abc"
        );
        assert_eq!(
            std::fs::read(root.path().join("installed/second")).unwrap(),
            b""
        );
        assert!(marker.exists());
    }
    #[test]
    fn installation_io_failure_cleans_staging_and_preserves_the_destination() {
        let root = tempfile::tempdir().unwrap();
        let mut installation = test_installation(root.path());
        let staging = installation.directory.path().to_owned();
        supply(&mut installation, root.path(), "first", b"abc");
        supply(&mut installation, root.path(), "second", b"");
        std::fs::write(root.path().join("installed"), b"existing destination").unwrap();
        assert!(installation.commit().is_err());
        assert!(!staging.exists());
        assert_eq!(
            std::fs::read(root.path().join("installed")).unwrap(),
            b"existing destination"
        );
    }
    #[test]
    fn file_verification_rejects_oversize_before_reading() {
        let file = tempfile::NamedTempFile::new().unwrap();
        file.as_file().set_len(MODEL_MAX_FILE_BYTES + 1).unwrap();
        let manifest = model_download_files().next().unwrap();
        assert!(manifest.validate_download(file.path()).is_err());
    }

    #[test]
    fn validate_checksum_accepts_match_and_refuses_mismatch() {
        assert!(validate_checksum("f", "aa", "aa").is_ok());
        let err = validate_checksum("model.onnx", "aa", "bb").expect_err("mismatch must refuse");
        let msg = err.to_string();
        assert!(msg.contains("model.onnx"), "names the file: {msg}");
        assert!(
            msg.contains("checksum mismatch"),
            "names the refusal: {msg}"
        );
    }

    #[test]
    fn load_verification_accepts_valid_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("first"), b"abc").unwrap();
        std::fs::write(dir.path().join("second"), b"").unwrap();
        let manifest = [
            (
                "first",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                "second",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
        ];

        let files = read_verified_model_files(dir.path(), &manifest).unwrap();
        assert_eq!(files.get("first").unwrap(), b"abc");
        assert_eq!(files.get("second").unwrap(), b"");
    }

    #[test]
    fn load_verification_reports_missing_file() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = [(
            "missing.json",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        )];

        let err = read_verified_model_files(dir.path(), &manifest)
            .expect_err("missing model file must refuse loading");
        assert!(err.to_string().contains("missing.json"));
    }

    #[test]
    fn load_verification_refuses_mismatch_without_changing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        std::fs::write(&path, b"substituted model").unwrap();
        let manifest = [(
            "model.onnx",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )];

        let err = read_verified_model_files(dir.path(), &manifest)
            .expect_err("mismatched model file must refuse loading");
        let message = err.to_string();
        assert!(message.contains("model.onnx"));
        assert!(message.contains("checksum mismatch"));
        assert!(message.contains("refusing to load"));
        assert_eq!(std::fs::read(path).unwrap(), b"substituted model");
    }

    #[test]
    fn cleanup_removes_only_a_still_invalid_manifest_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("model.onnx");
        let sibling = directory.path().join("tokenizer.json");
        let manifest = [(
            "model.onnx",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        )];
        std::fs::write(&path, b"wrong bytes").unwrap();
        assert!(matches!(
            read_verified_model_files(directory.path(), &manifest),
            Err(EmbeddingsError::InvalidModelFile { .. })
        ));
        std::fs::write(&path, b"abc").unwrap();
        assert!(!delete_invalid_file(directory.path(), &manifest, "model.onnx").unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), b"abc");

        for (name, _) in MODEL_FILES {
            std::fs::write(directory.path().join(name), b"wrong bytes").unwrap();
        }
        assert!(model_files_present(directory.path()));
        assert!(delete_invalid_file(directory.path(), &manifest, "model.onnx").unwrap());
        assert!(!model_files_present(directory.path()));
        assert_eq!(std::fs::read(sibling).unwrap(), b"wrong bytes");
    }

    /// Manual release-mode measurement of the incremental hashing work. Reads
    /// happen before timing because `Embedder::load` already had to materialize
    /// these bytes; this isolates the verification added by this change.
    #[test]
    #[ignore = "manual benchmark; requires the installed default model"]
    fn measure_installed_model_hashing() {
        use sha2::Digest;
        use std::hint::black_box;

        let dir = default_model_dir();
        let files: Vec<Vec<u8>> = read_verified_model_files(&dir, MODEL_FILES)
            .unwrap()
            .into_values()
            .collect();
        let total_bytes: usize = files.iter().map(Vec::len).sum();
        let mut samples = Vec::with_capacity(21);
        for _ in 0..21 {
            let started = std::time::Instant::now();
            for bytes in &files {
                black_box(sha2::Sha256::digest(bytes));
            }
            samples.push(started.elapsed());
        }
        samples.sort_unstable();
        eprintln!(
            "hashed {total_bytes} bytes; median={:?}; min={:?}; max={:?}",
            samples[samples.len() / 2],
            samples[0],
            samples[samples.len() - 1]
        );
    }
}

/// Loads the default model from `default_model_dir()`.
/// Returns `Err` if model files are missing or loading fails.
pub async fn load_default_embedder() -> Result<Arc<Embedder>, EmbeddingsError> {
    let model_dir = default_model_dir();
    if !model_files_present(&model_dir) {
        return Err(EmbeddingsError::Model(format!(
            "model not found at {} — open the Xaga desktop app to download the search model",
            model_dir.display()
        )));
    }
    let embedder = tokio::task::spawn_blocking(move || Embedder::load(&model_dir))
        .await
        .map_err(|e| EmbeddingsError::Model(e.to_string()))??;
    Ok(Arc::new(embedder))
}

// ── Embedder ──────────────────────────────────────────────────────────────────

pub struct Embedder {
    model: fastembed::TextEmbedding,
}

impl Embedder {
    /// Loads the embedding model from `model_dir`.
    /// All five required files must match the pinned manifest before any bytes
    /// are passed to fastembed or ONNX Runtime.
    pub(crate) fn load(model_dir: &Path) -> Result<Self, EmbeddingsError> {
        let mut files = read_verified_model_files(model_dir, MODEL_FILES)?;
        let mut take = |name: &str| -> Result<Vec<u8>, EmbeddingsError> {
            files.remove(name).ok_or_else(|| {
                EmbeddingsError::Model(format!("{name}: missing from verified model manifest"))
            })
        };
        let model = fastembed::TextEmbedding::try_new_from_user_defined(
            fastembed::UserDefinedEmbeddingModel {
                onnx_file: take("model.onnx")?,
                tokenizer_files: fastembed::TokenizerFiles {
                    tokenizer_file: take("tokenizer.json")?,
                    config_file: take("config.json")?,
                    special_tokens_map_file: take("special_tokens_map.json")?,
                    tokenizer_config_file: take("tokenizer_config.json")?,
                },
            },
            fastembed::InitOptionsUserDefined::default(),
        )
        .map_err(|e| EmbeddingsError::Model(e.to_string()))?;
        Ok(Embedder { model })
    }

    /// Returns a human-readable label for the compute device.
    pub fn device_label(&self) -> &'static str {
        "ONNX CPU"
    }

    /// Embeds `title + body` and returns a 384-dimensional L2-normalised vector.
    pub fn embed(&self, title: &str, body: &str) -> Result<Vec<f32>, EmbeddingsError> {
        log::debug!("embed title {title}");
        let text = format!("{title}\n\n{body}");

        let mut vecs = self
            .model
            .embed(vec![text], None)
            .map_err(|e| EmbeddingsError::Model(e.to_string()))?;
        vecs.pop()
            .ok_or_else(|| EmbeddingsError::Model("embed returned empty".into()))
    }
}
