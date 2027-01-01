//! Images that WebKit already downloaded for a loader's page. Reading them sends no
//! request, so image hosts see only what the page itself requested.
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use crate::article_diagnostics::{ArticleDiagnosticOutcome, ArticleLoadAttempt};

/// The capture continues without images after this.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_ARCHIVE_BYTES: usize = 256 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 24 * 1024 * 1024;

/// The parts of a WebKit web archive that hold the page's own resources.
#[derive(serde::Deserialize)]
struct Archive {
    #[serde(rename = "WebSubresources", default)]
    resources: Vec<Resource>,
}

#[derive(serde::Deserialize)]
struct Resource {
    #[serde(rename = "WebResourceURL")]
    url: String,
    #[serde(rename = "WebResourceMIMEType", default)]
    mime_type: String,
    #[serde(rename = "WebResourceData")]
    data: plist::Data,
}

#[derive(Default)]
struct SelectedImages {
    /// `data:` URIs by the address the page gave.
    images: HashMap<String, String>,
    not_downloaded: usize,
    not_image: usize,
    over_limit: usize,
}

fn without_fragment(url: &str) -> &str {
    url.split_once('#').map_or(url, |(address, _)| address)
}

fn is_image_type(mime_type: &str) -> bool {
    mime_type.strip_prefix("image/").is_some_and(|subtype| {
        !subtype.is_empty()
            && subtype
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
    })
}

/// Takes the images at `urls` from `archive`, in the order of `urls`.
fn select_images(archive: &[u8], urls: Vec<String>) -> Result<SelectedImages, plist::Error> {
    use base64::Engine;
    let archive: Archive = plist::from_bytes(archive)?;
    let resources: HashMap<&str, &Resource> = archive
        .resources
        .iter()
        .map(|resource| (without_fragment(&resource.url), resource))
        .collect();
    let mut selected = SelectedImages::default();
    let mut total = 0;
    for url in urls {
        let Some(resource) = resources.get(without_fragment(&url)) else {
            selected.not_downloaded += 1;
            continue;
        };
        let bytes: &[u8] = resource.data.as_ref();
        if bytes.is_empty() || !is_image_type(&resource.mime_type) {
            selected.not_image += 1;
        } else if bytes.len() > MAX_IMAGE_BYTES || total + bytes.len() > MAX_TOTAL_BYTES {
            selected.over_limit += 1;
        } else {
            total += bytes.len();
            let payload = base64::engine::general_purpose::STANDARD.encode(bytes);
            selected
                .images
                .insert(url, format!("data:{};base64,{payload}", resource.mime_type));
        }
    }
    Ok(selected)
}

#[cfg(target_os = "macos")]
async fn read_archive<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
) -> Result<Vec<u8>, &'static str> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    crate::webkit::article_loader_bridge::read_web_archive(
        window,
        MAX_ARCHIVE_BYTES,
        move |archive| {
            let _ = tx.send(archive);
        },
    )
    .map_err(|_| "the window is unavailable")?;
    rx.await.map_err(|_| "the window closed")?
}

#[cfg(not(target_os = "macos"))]
async fn read_archive<R: tauri::Runtime>(
    _window: &tauri::WebviewWindow<R>,
) -> Result<Vec<u8>, &'static str> {
    Err("web archives need WebKit on macOS")
}

/// Returns `data:` URIs for the images at `urls` that the page in `window` has
/// downloaded. A failure leaves the article without those images.
pub(crate) async fn read<R: tauri::Runtime>(
    window: &tauri::WebviewWindow<R>,
    urls: Vec<String>,
    attempt: &ArticleLoadAttempt,
) -> HashMap<String, String> {
    let mut seen = HashSet::new();
    let urls: Vec<_> = urls
        .into_iter()
        .filter(|url| seen.insert(url.clone()))
        .collect();
    if urls.is_empty() {
        return HashMap::new();
    }
    let report = |outcome, code: &str, detail: &str| {
        attempt.add_event("native", "image_capture", outcome, code, detail);
    };
    report(
        ArticleDiagnosticOutcome::Started,
        "image:attempted",
        &format!("reading images the page downloaded; count={}", urls.len()),
    );
    let result = tokio::time::timeout(READ_TIMEOUT, async {
        let archive = read_archive(window).await?;
        tauri::async_runtime::spawn_blocking(move || select_images(&archive, urls))
            .await
            .map_err(|_| "reading the archive stopped")?
            .map_err(|_| "the archive is invalid")
    })
    .await
    .unwrap_or(Err("reading took too long"));
    let selected = match result {
        Ok(selected) => selected,
        Err(reason) => {
            report(
                ArticleDiagnosticOutcome::Warning,
                "image:unavailable",
                reason,
            );
            return HashMap::new();
        }
    };
    for (count, outcome, code) in [
        (
            selected.images.len(),
            ArticleDiagnosticOutcome::Succeeded,
            "image:captured",
        ),
        (
            selected.not_downloaded,
            ArticleDiagnosticOutcome::Skipped,
            "image:not-downloaded",
        ),
        (
            selected.not_image,
            ArticleDiagnosticOutcome::Warning,
            "image:not-image",
        ),
        (
            selected.over_limit,
            ArticleDiagnosticOutcome::Warning,
            "image:size-limit",
        ),
    ] {
        if count > 0 {
            report(outcome, code, &format!("count={count}"));
        }
    }
    selected.images
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(resources: &[(&str, &str, usize)]) -> Vec<u8> {
        let resources = resources
            .iter()
            .map(|(url, mime_type, length)| {
                plist::Value::Dictionary(plist::Dictionary::from_iter([
                    ("WebResourceURL", plist::Value::from(*url)),
                    ("WebResourceMIMEType", plist::Value::from(*mime_type)),
                    ("WebResourceData", plist::Value::Data(vec![1; *length])),
                ]))
            })
            .collect();
        let mut bytes = Vec::new();
        plist::Value::Dictionary(plist::Dictionary::from_iter([
            (
                "WebMainResource",
                plist::Value::Dictionary(plist::Dictionary::new()),
            ),
            ("WebSubresources", plist::Value::Array(resources)),
        ]))
        .to_writer_binary(&mut bytes)
        .unwrap();
        bytes
    }

    #[test]
    fn selects_only_requested_images() {
        let archive = archive(&[
            ("https://a.test/photo.png", "image/png", 3),
            ("https://a.test/sprite.svg", "image/svg+xml", 3),
            ("https://a.test/page.png", "text/html", 3),
            ("https://ads.test/pixel.gif", "image/gif", 3),
        ]);
        let selected = select_images(
            &archive,
            [
                "https://a.test/photo.png",
                "https://a.test/sprite.svg#icon",
                "https://a.test/page.png",
                "https://a.test/lazy.png",
            ]
            .map(String::from)
            .to_vec(),
        )
        .unwrap();
        assert_eq!(
            selected.images,
            HashMap::from([
                (
                    "https://a.test/photo.png".into(),
                    "data:image/png;base64,AQEB".into()
                ),
                (
                    "https://a.test/sprite.svg#icon".into(),
                    "data:image/svg+xml;base64,AQEB".into()
                ),
            ])
        );
        assert_eq!((selected.not_image, selected.not_downloaded), (1, 1));
    }

    #[test]
    fn limits_each_image_and_the_total() {
        let names: Vec<_> = (0..13).map(|i| format!("https://a.test/{i}")).collect();
        let mut resources: Vec<_> = names
            .iter()
            .map(|url| (url.as_str(), "image/png", MAX_IMAGE_BYTES))
            .collect();
        resources.push(("https://a.test/large", "image/png", MAX_IMAGE_BYTES + 1));
        let mut urls = vec!["https://a.test/large".to_owned()];
        urls.extend(names.clone());
        let selected = select_images(&archive(&resources), urls).unwrap();
        assert_eq!(selected.images.len(), 12);
        assert_eq!(selected.over_limit, 2);
    }

    #[test]
    fn rejects_a_mime_type_that_cannot_name_an_image() {
        for mime_type in ["", "text/html", "image/", "image/png;x=1", "image/a,b"] {
            assert!(!is_image_type(mime_type), "{mime_type}");
        }
        assert!(select_images(b"not an archive", Vec::new()).is_err());
    }
}
