//! Shared staging and explicit byte-validation boundary. No network or library
//! writes happen here; consumers persist only the validator's accepted output.
use std::{
    fs::File,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

pub(crate) trait ByteValidator: Send + 'static {
    type Accepted: Send + 'static;
    fn validate(self, bytes: &[u8]) -> Result<Self::Accepted, String>;

    /// Byte consumers keep their bounded read. File consumers may instead
    /// validate incrementally and return ownership of the accepted staging.
    fn validate_file(self, file: StagedFile) -> Result<Self::Accepted, String>
    where
        Self: Sized,
    {
        self.validate(&file.read_bytes()?)
    }
}

/// Owns temporary bytes through validation and consumption. Returning this
/// value from a validator transfers cleanup responsibility with the file;
/// rejecting it or abandoning the accepted output removes staging.
#[derive(Debug)]
pub(crate) struct StagedFile {
    _directory: tempfile::TempDir,
    path: PathBuf,
    max_bytes: u64,
}
impl StagedFile {
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    fn check(&self) -> Result<(), String> {
        let metadata =
            std::fs::symlink_metadata(&self.path).map_err(|_| "downloaded file is missing")?;
        if !metadata.file_type().is_file() || metadata.len() > self.max_bytes {
            return Err("downloaded file exceeds policy or is not a regular file".into());
        }
        Ok(())
    }

    fn read_bytes(&self) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        File::open(&self.path)
            .map_err(|_| "cannot read downloaded file")?
            .take(self.max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|_| "cannot read downloaded file")?;
        if bytes.len() as u64 > self.max_bytes {
            return Err("download exceeds byte limit".into());
        }
        Ok(bytes)
    }
}

pub(crate) struct StagedDownload<V: ByteValidator> {
    file: StagedFile,
    validator: V,
}
impl<V: ByteValidator> StagedDownload<V> {
    pub(crate) fn new(validator: V, max_bytes: u64) -> Result<Self, String> {
        // OS-private temporary storage; remote filenames never enter this path.
        let directory = tempfile::Builder::new()
            .prefix("xaga-resource-")
            .tempdir()
            .map_err(|_| "cannot create download staging directory")?;
        let path = directory.path().join("resource");
        Ok(Self {
            file: StagedFile {
                _directory: directory,
                path,
                max_bytes,
            },
            validator,
        })
    }
    pub(crate) fn path(&self) -> &Path {
        self.file.path()
    }
    pub(crate) fn finish(self, success: bool) -> Result<V::Accepted, String> {
        if !success {
            return Err("download failed or was cancelled".into());
        }
        self.file.check()?;
        self.validator.validate_file(self.file)
    }
}

/// Favicon conversion is a consumer operation, after shared image validation.
/// Formats without a Rust thumbnail decoder retain their validated original bytes.
pub(crate) fn prepare_favicon(data: String) -> Result<String, String> {
    use base64::Engine;
    let (header, payload) = data.split_once(',').ok_or("invalid image payload")?;
    if matches!(
        header,
        "data:image/svg+xml;base64" | "data:image/avif;base64"
    ) {
        return Ok(data);
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .map_err(|_| "invalid image payload")?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "unrecognized image bytes")?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let icon = reader
        .decode()
        .map_err(|_| "cannot decode icon")?
        .thumbnail(64, 64);
    let mut png = Cursor::new(Vec::new());
    icon.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| "cannot encode icon")?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png.into_inner())
    ))
}

/// Parse SVG as data, without rendering, executing scripts, resolving entities,
/// or fetching external resources. Stored bytes remain untrusted at render time.
fn validate_svg(bytes: &[u8]) -> Result<(), String> {
    use quick_xml::{NsReader, events::Event, name::ResolveResult};
    let mut reader = NsReader::from_reader(bytes);
    let mut depth = 0usize;
    let mut root = false;
    loop {
        let (namespace, event) = reader
            .read_resolved_event()
            .map_err(|_| "invalid SVG XML")?;
        match event {
            Event::Start(ref element) | Event::Empty(ref element) => {
                if depth == 0 {
                    if root
                        || element.local_name().as_ref() != b"svg"
                        || !matches!(namespace, ResolveResult::Bound(ref ns) if ns.as_ref() == b"http://www.w3.org/2000/svg")
                    {
                        return Err("not an SVG document".into());
                    }
                    root = true;
                }
                // Parse attributes too: quick-xml reads these lazily.
                for attr in element.attributes() {
                    attr.map_err(|_| "invalid SVG attribute")?;
                }
                if matches!(event, Event::Start(_)) {
                    depth += 1;
                }
            }
            Event::End(_) => {
                depth = depth.checked_sub(1).ok_or("invalid SVG XML")?;
            }
            Event::Text(ref text) if depth == 0 && !text.iter().all(u8::is_ascii_whitespace) => {
                return Err("text outside SVG root".into());
            }
            Event::CData(_) if depth == 0 => return Err("text outside SVG root".into()),
            Event::Eof => {
                return if root && depth == 0 {
                    Ok(())
                } else {
                    Err("incomplete SVG document".into())
                };
            }
            _ => {}
        }
    }
}

/// Keep libavif's decoder and its borrowed input within one validation call.
struct AvifDecoder(std::ptr::NonNull<libavif_sys::avifDecoder>);

impl Drop for AvifDecoder {
    fn drop(&mut self) {
        // SAFETY: created by avifDecoderCreate, owned exclusively, destroyed once.
        unsafe { libavif_sys::avifDecoderDestroy(self.0.as_ptr()) };
    }
}

fn is_avif(bytes: &[u8]) -> bool {
    let data = libavif_sys::avifROData {
        data: bytes.as_ptr(),
        size: bytes.len(),
    };
    // SAFETY: the read-only slice remains alive for this synchronous call.
    unsafe { libavif_sys::avifPeekCompatibleFileType(&data) != 0 }
}

/// Decode each frame, without RGB conversion or collecting frame outputs.
/// Count and dimensions are limited before decoding, and work is also bounded
/// by cumulative frame pixels. Accepted bytes remain unchanged.
fn validate_avif(bytes: &[u8]) -> Result<(), String> {
    use libavif_sys::*;
    const MAX_FRAME_PIXELS: u32 = 8 * 1024 * 1024;
    const MAX_FRAMES: u32 = 256;
    const MAX_TOTAL_PIXELS: u64 = 64 * 1024 * 1024;

    // SAFETY: the decoder is exclusively owned by this scope. Its input borrows
    // bytes, which outlives the decoder. Pointers returned by the library are
    // checked before use; no Rust references survive a mutating library call.
    unsafe {
        let decoder = AvifDecoder(
            std::ptr::NonNull::new(avifDecoderCreate()).ok_or("cannot create AVIF decoder")?,
        );
        let raw = decoder.0.as_ptr();
        (*raw).maxThreads = 1;
        (*raw).imageSizeLimit = MAX_FRAME_PIXELS;
        (*raw).imageCountLimit = MAX_FRAMES;
        (*raw).ignoreExif = AVIF_TRUE as _;
        (*raw).ignoreXMP = AVIF_TRUE as _;
        if avifDecoderSetIOMemory(raw, bytes.as_ptr(), bytes.len()) != AVIF_RESULT_OK
            || avifDecoderParse(raw) != AVIF_RESULT_OK
        {
            return Err("invalid, unsupported, or oversized AVIF container".into());
        }
        let count = (*raw).imageCount;
        let image = (*raw).image;
        if image.is_null() || count <= 0 || count as u32 > MAX_FRAMES {
            return Err("invalid AVIF frame count".into());
        }
        let pixels = u64::from((*image).width) * u64::from((*image).height);
        if pixels == 0
            || pixels > u64::from(MAX_FRAME_PIXELS)
            || pixels * count as u64 > MAX_TOTAL_PIXELS
        {
            return Err("AVIF exceeds frame pixel budget".into());
        }
        for _ in 0..count {
            if avifDecoderNextImage(raw) != AVIF_RESULT_OK {
                return Err("invalid AVIF frame".into());
            }
        }
    }
    Ok(())
}

/// Content images retain their original encoding, dimensions and animation.
/// The persistence read cap also bounds acquisition, so every accepted resource
/// can subsequently be read by the reader.
pub(crate) const IMAGE_MAX_BYTES: u64 = 8 * 1024 * 1024;
pub(crate) struct ImageValidator;
impl ByteValidator for ImageValidator {
    type Accepted = String;
    fn validate(self, bytes: &[u8]) -> Result<String, String> {
        use base64::Engine;
        if bytes.len() as u64 > IMAGE_MAX_BYTES {
            return Err("image exceeds byte limit".into());
        }
        let format = image::guess_format(bytes).ok();
        let media = if is_avif(bytes) {
            validate_avif(bytes)?;
            "image/avif"
        } else if format.is_none() {
            validate_svg(bytes)?;
            "image/svg+xml"
        } else {
            let media = match format {
                Some(image::ImageFormat::Png) => "image/png",
                Some(image::ImageFormat::Jpeg) => "image/jpeg",
                Some(image::ImageFormat::Gif) => "image/gif",
                Some(image::ImageFormat::WebP) => "image/webp",
                Some(image::ImageFormat::Ico) => "image/x-icon",
                _ => return Err("unsupported image format".into()),
            };
            let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format.unwrap());
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(32 * 1024 * 1024);
            reader.limits(limits);
            reader
                .decode()
                .map_err(|_| "invalid, unsupported, or oversized image")?;
            media
        };
        Ok(format!(
            "data:{media};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }
}

/// Renderer bytes cross the same validator as a native download. MIME supplied
/// by the page is not evidence of format.
pub(crate) fn validate_image_data(data: &str) -> Result<String, String> {
    use base64::Engine;
    if data.len() > (IMAGE_MAX_BYTES as usize * 4 / 3) + 128 {
        return Err("image exceeds byte limit".into());
    }
    let (header, payload) = data.split_once(',').ok_or("invalid image payload")?;
    if !header.starts_with("data:") || !header.ends_with(";base64") {
        return Err("invalid image payload".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .map_err(|_| "invalid image payload")?;
    ImageValidator.validate(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn content_images_preserve_original_bytes_dimensions_and_encoding() {
        use base64::Engine;
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(1200, 300)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let original = bytes.into_inner();
        let accepted = ImageValidator.validate(&original).unwrap();
        let restored = base64::engine::general_purpose::STANDARD
            .decode(accepted.split_once(',').unwrap().1)
            .unwrap();
        assert_eq!(restored, original);
        assert!(ImageValidator.validate(b"<html>error</html>").is_err());
        assert!(validate_image_data("data:image/png;base64,PGh0bWw+").is_err());
    }

    #[test]
    fn svg_uses_the_same_acceptance_for_download_callback_and_favicon() {
        use base64::Engine;
        let svg = br#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="red"/></svg>"#;
        let accepted = ImageValidator.validate(svg).unwrap();
        assert!(accepted.starts_with("data:image/svg+xml;base64,"));
        assert_eq!(prepare_favicon(accepted.clone()).unwrap(), accepted);
        // A page's MIME claim does not decide format acceptance.
        let callback = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(svg)
        );
        assert_eq!(validate_image_data(&callback).unwrap(), accepted);
        let job = StagedDownload::new(ImageValidator, IMAGE_MAX_BYTES).unwrap();
        std::fs::write(job.path(), svg).unwrap();
        assert_eq!(job.finish(true).unwrap(), accepted);
        for invalid in [
            b"<html>error</html>".as_slice(),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"><g></svg>",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\">",
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/><html/>",
            b"<svg xmlns=\"https://wrong.example\"/>",
        ] {
            assert!(ImageValidator.validate(invalid).is_err());
        }
    }

    #[test]
    fn svg_validation_parses_without_transforming_active_content() {
        use base64::Engine;
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script><image href="https://example.invalid/image"/></svg>"#;
        let accepted = ImageValidator.validate(svg).unwrap();
        assert_eq!(
            base64::engine::general_purpose::STANDARD
                .decode(accepted.split_once(',').unwrap().1)
                .unwrap(),
            svg
        );
    }

    #[test]
    fn avif_uses_the_same_acceptance_for_download_callback_and_favicon() {
        use base64::Engine;
        for bytes in [
            include_bytes!("../tests/fixtures/color-profile.avif").as_slice(),
            include_bytes!("../tests/fixtures/animated.avif").as_slice(),
        ] {
            let accepted = ImageValidator.validate(bytes).unwrap();
            assert!(accepted.starts_with("data:image/avif;base64,"));
            assert_eq!(prepare_favicon(accepted.clone()).unwrap(), accepted);
            assert_eq!(validate_image_data(&accepted).unwrap(), accepted);
            assert_eq!(
                base64::engine::general_purpose::STANDARD
                    .decode(accepted.split_once(',').unwrap().1)
                    .unwrap(),
                bytes
            );
            let job = StagedDownload::new(ImageValidator, IMAGE_MAX_BYTES).unwrap();
            std::fs::write(job.path(), bytes).unwrap();
            assert_eq!(job.finish(true).unwrap(), accepted);
            assert!(ImageValidator.validate(&bytes[..32]).is_err());
            assert!(ImageValidator.validate(&bytes[..bytes.len() - 1]).is_err());
        }
        assert!(
            ImageValidator
                .validate(&vec![0; IMAGE_MAX_BYTES as usize + 1])
                .is_err()
        );
    }

    #[test]
    fn animated_avif_validates_later_frames_and_cleans_rejected_staging() {
        let bytes = include_bytes!("../tests/fixtures/animated.avif");
        let mut corrupt = bytes.to_vec();
        // This generated fixture's first stsz describes two color samples;
        // its second color sample is the final media payload in the file.
        let table = corrupt
            .windows(4)
            .position(|window| window == b"stsz")
            .unwrap();
        let last_size =
            u32::from_be_bytes(corrupt[table + 20..table + 24].try_into().unwrap()) as usize;
        let last_start = corrupt.len() - last_size;
        corrupt[last_start..].fill(0);
        // Establish that checking only the first frame would accept this file.
        // SAFETY: exclusive decoder ownership, input alive until after Drop.
        unsafe {
            use libavif_sys::*;
            let decoder = AvifDecoder(std::ptr::NonNull::new(avifDecoderCreate()).unwrap());
            let raw = decoder.0.as_ptr();
            (*raw).maxThreads = 1;
            assert_eq!(
                avifDecoderSetIOMemory(raw, corrupt.as_ptr(), corrupt.len()),
                AVIF_RESULT_OK
            );
            assert_eq!(avifDecoderParse(raw), AVIF_RESULT_OK);
            assert_eq!(avifDecoderNextImage(raw), AVIF_RESULT_OK);
        }
        assert!(ImageValidator.validate(&corrupt).is_err());
        let job = StagedDownload::new(ImageValidator, IMAGE_MAX_BYTES).unwrap();
        let path = job.path().to_owned();
        std::fs::write(&path, corrupt).unwrap();
        assert!(job.finish(true).is_err());
        assert!(!path.parent().unwrap().exists());
    }

    #[test]
    fn avif_rejects_frame_and_pixel_budgets() {
        for bytes in [
            include_bytes!("../tests/fixtures/avif-too-many-frames.avif").as_slice(),
            include_bytes!("../tests/fixtures/avif-too-many-pixels.avif").as_slice(),
            include_bytes!("../tests/fixtures/avif-oversized.avif").as_slice(),
        ] {
            assert!(ImageValidator.validate(bytes).is_err());
        }
        // Constant-sized samples can declare billions of frames in a small box.
        let mut bytes = include_bytes!("../tests/fixtures/animated.avif").to_vec();
        let table = bytes
            .windows(4)
            .position(|window| window == b"stsz")
            .unwrap();
        bytes[table + 8..table + 12].copy_from_slice(&1_u32.to_be_bytes());
        bytes[table + 12..table + 16].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(ImageValidator.validate(&bytes).is_err());
    }

    struct Signature;
    impl ByteValidator for Signature {
        type Accepted = Vec<u8>;
        fn validate(self, bytes: &[u8]) -> Result<Vec<u8>, String> {
            if bytes.starts_with(b"accepted") {
                Ok(bytes.to_vec())
            } else {
                Err("rejected".into())
            }
        }
    }
    #[test]
    fn validation_is_required_and_staging_is_cleaned_on_all_results() {
        for (bytes, success, accepted) in [
            (b"accepted".as_slice(), true, true),
            (b"bad", true, false),
            (b"accepted", false, false),
        ] {
            let job = StagedDownload::new(Signature, 16).unwrap();
            let path = job.path().to_owned();
            std::fs::write(&path, bytes).unwrap();
            assert_eq!(job.finish(success).is_ok(), accepted);
            assert!(!path.parent().unwrap().exists());
        }
    }
    struct FileChecksum(&'static str);
    impl ByteValidator for FileChecksum {
        type Accepted = StagedFile;

        fn validate(self, _: &[u8]) -> Result<StagedFile, String> {
            panic!("file validation must not materialize the download")
        }

        fn validate_file(self, file: StagedFile) -> Result<StagedFile, String> {
            use sha2::Digest;
            let mut source = File::open(file.path()).map_err(|error| error.to_string())?;
            let mut hash = sha2::Sha256::new();
            std::io::copy(&mut source, &mut hash).map_err(|error| error.to_string())?;
            if format!("{:x}", hash.finalize()) != self.0 {
                return Err("checksum mismatch".into());
            }
            Ok(file)
        }
    }

    #[test]
    fn file_validation_transfers_staging_until_the_consumer_releases_it() {
        let checksum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let job = StagedDownload::new(FileChecksum(checksum), 16).unwrap();
        let path = job.path().to_owned();
        std::fs::write(&path, b"abc").unwrap();
        let accepted = job.finish(true).unwrap();
        assert_eq!(std::fs::read(accepted.path()).unwrap(), b"abc");
        assert!(path.exists());

        // The installer may move the accepted file without releasing its owner.
        let installation = tempfile::tempdir().unwrap();
        let installed = installation.path().join("model");
        std::fs::rename(accepted.path(), &installed).unwrap();
        drop(accepted);
        assert!(!path.parent().unwrap().exists());
        assert_eq!(std::fs::read(installed).unwrap(), b"abc");
    }

    #[test]
    fn rejected_or_abandoned_accepted_files_release_staging() {
        let checksum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        for (bytes, success) in [(b"abc".as_slice(), true), (b"bad", true), (b"abc", false)] {
            let job = StagedDownload::new(FileChecksum(checksum), 16).unwrap();
            let directory = job.path().parent().unwrap().to_owned();
            std::fs::write(job.path(), bytes).unwrap();
            let accepted = job.finish(success);
            assert_eq!(accepted.is_ok(), bytes == b"abc" && success);
            if accepted.is_ok() {
                assert!(directory.exists());
            } else {
                assert!(!directory.exists());
            }
            drop(accepted);
            assert!(!directory.exists());
        }
    }

    #[test]
    fn rejects_oversize_and_cleans_abandoned_downloads() {
        let job = StagedDownload::new(Signature, 2).unwrap();
        let path = job.path().to_owned();
        std::fs::write(&path, b"accepted").unwrap();
        assert!(job.finish(true).is_err());
        assert!(!path.exists());
        let job = StagedDownload::new(Signature, 16).unwrap();
        let dir = job.path().parent().unwrap().to_owned();
        drop(job);
        assert!(!dir.exists());
    }
    #[cfg(unix)]
    #[test]
    fn staging_does_not_follow_a_symlink() {
        let outside = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(outside.path(), b"accepted").unwrap();
        let job = StagedDownload::new(Signature, 16).unwrap();
        std::os::unix::fs::symlink(outside.path(), job.path()).unwrap();
        assert!(job.finish(true).is_err());
        assert_eq!(std::fs::read(outside.path()).unwrap(), b"accepted");
    }
    #[test]
    fn image_acceptance_does_not_depend_on_favicon_dimensions() {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(2049, 1)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        assert!(ImageValidator.validate(bytes.get_ref()).is_ok());
    }

    #[test]
    fn favicon_thumbnailing_follows_shared_validation() {
        assert!(
            ImageValidator
                .validate(b"<html>not an icon</html>")
                .is_err()
        );
        let input = image::DynamicImage::new_rgba8(100, 40);
        let mut bytes = Cursor::new(Vec::new());
        input.write_to(&mut bytes, image::ImageFormat::Ico).unwrap();
        let output = prepare_favicon(ImageValidator.validate(bytes.get_ref()).unwrap()).unwrap();
        use base64::Engine;
        let png = base64::engine::general_purpose::STANDARD
            .decode(output.strip_prefix("data:image/png;base64,").unwrap())
            .unwrap();
        let result = image::load_from_memory(&png).unwrap();
        assert_eq!((result.width(), result.height()), (64, 26));
    }
}

/// Existing PDF format check, injected into the same staging boundary as icons.
pub(crate) struct PdfValidator;
impl ByteValidator for PdfValidator {
    type Accepted = Vec<u8>;
    fn validate(self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        xaga_core::persistence::pdfs::validate(bytes)?;
        Ok(bytes.to_vec())
    }
}

/// The native model purpose carries its compiled manifest entry.
pub(crate) struct ModelValidator(pub(crate) xaga_core::embeddings::model::ModelFile);
impl ByteValidator for ModelValidator {
    type Accepted = StagedFile;
    fn validate(self, _: &[u8]) -> Result<StagedFile, String> {
        Err("model validation requires an owned staged file".into())
    }
    fn validate_file(self, file: StagedFile) -> Result<StagedFile, String> {
        self.0
            .validate_download(file.path())
            .map_err(|error| error.to_string())?;
        Ok(file)
    }
}
