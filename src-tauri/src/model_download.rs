//! Coordinates a user-requested model set through the article loader.
use crate::{
    article_diagnostics::ArticleDiagnostics,
    article_loader::{self, LoaderPurpose, PendingRequests},
    settings::AccountLease,
    startup::{emit_embedding_startup, emit_embedding_status},
};
use std::sync::Arc;
use tauri::Manager;
use xaga_core::{
    embeddings::{
        EmbeddingStartupState, EmbeddingStartupStatus,
        model::{ModelInstallation, model_download_files},
    },
    network_proxy,
};

// A 91 MB file at 1 Mbit/s needs about twelve minutes. Model transfers use
// fifteen minutes per file, independently of the article's ten-second budget.
const MODEL_FILE_TIMEOUT_SECS: u64 = 15 * 60;

pub(crate) async fn download(
    app: &tauri::AppHandle,
    lease: Arc<AccountLease>,
) -> Result<(), String> {
    let mut installation = ModelInstallation::new().map_err(|error| error.to_string())?;
    for file in model_download_files() {
        let attempt = app
            .state::<ArticleDiagnostics>()
            .create_attempt("model_download");
        emit_embedding_status(
            app,
            EmbeddingStartupStatus {
                filename: Some(file.name().into()),
                diagnostic_id: Some(attempt.get_id()),
                ..EmbeddingStartupState::Downloading.into()
            },
        );
        let proxy_attempt = attempt.clone();
        let config = app
            .state::<network_proxy::ProxyConfig>()
            .inner()
            .clone()
            .with_observer(Arc::new(move |code, detail| {
                proxy_attempt.add_event(
                    "proxy",
                    "network",
                    crate::article_diagnostics::ArticleDiagnosticOutcome::Warning,
                    code,
                    detail,
                );
            }));
        let proxy = Arc::new(
            network_proxy::start_scoped(config)
                .await
                .map_err(|error| error.to_string())?,
        );
        let rules = article_loader::easyprivacy_rules(
            *app.state::<crate::AppState>()
                .easyprivacy_enabled
                .read()
                .unwrap(),
        );
        let capture = article_loader::load_via_webview(
            app,
            &app.state::<PendingRequests>(),
            &file.download_url(),
            MODEL_FILE_TIMEOUT_SECS,
            None,
            false,
            LoaderPurpose::Model(file),
            false,
            false,
            false,
            false,
            rules,
            &[],
            false,
            proxy,
            attempt,
        )
        .await?;
        if let Some(error) = capture.download_error {
            return Err(error);
        }
        let accepted = capture
            .model_file
            .ok_or("WebKit did not deliver a validated model file")?;
        // Hold the account right even if an aborted async task leaves this
        // blocking copy finishing in the background. Its output then drops.
        let copy_lease = lease.clone();
        installation = tokio::task::spawn_blocking(move || {
            let _lease = copy_lease;
            installation
                .accept_file(file, accepted.path())
                .map_err(|error| error.to_string())?;
            Ok::<_, String>(installation)
        })
        .await
        .map_err(|error| error.to_string())??;
    }
    emit_embedding_startup(app, EmbeddingStartupState::Installing);
    tokio::task::spawn_blocking(move || {
        let _lease = lease;
        installation.commit().map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}
