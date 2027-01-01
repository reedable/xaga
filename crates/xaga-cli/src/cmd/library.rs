use crate::die;
use clap::{Args, Subcommand};
use std::path::Path;
use xaga_core::library::upgrade_library;
use xaga_core::library::{self, LibraryLocation};

#[derive(Args)]
#[command(arg_required_else_help = true)]
pub struct LibraryArgs {
    #[command(subcommand)]
    pub subcommand: LibraryCommand,
}

#[derive(Subcommand)]
pub enum LibraryCommand {
    /// Show the stored format and incomplete upgrade state without modifying the library
    Info,
    /// Upgrade legacy reading state and favorites and reconcile the library cache
    Upgrade,
}

/// The CLI supplies its application version at runtime; core owns no global
/// version for the user's libraries.
pub(crate) fn application_version() -> library::LibraryVersion {
    library::LibraryVersion::new(
        env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap(),
        env!("CARGO_PKG_VERSION_MINOR").parse().unwrap(),
    )
}

pub async fn handle(command: LibraryCommand, data_dir: &Path) {
    if !data_dir.is_dir() {
        die("library directory does not exist");
    }
    match command {
        LibraryCommand::Info => {
            let manifest =
                library::LibraryManifest::read(data_dir).unwrap_or_else(|error| die(error));
            println!("Library: {}", data_dir.display());
            match manifest {
                None => println!("Library version: unversioned"),
                Some(manifest) => {
                    let version = manifest
                        .format_version()
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "unversioned".into());
                    println!("Library version: {version}");
                    if let Some(target) = manifest.migration_target() {
                        println!("Upgrade: incomplete; target version {target}");
                    }
                }
            }
            println!("Application major.minor: {}", application_version());
        }
        LibraryCommand::Upgrade => {
            let target = application_version();
            let check_supported = || {
                if library::LibraryStatus::read(data_dir, target, false).open_blocked {
                    die(
                        "This Xaga version cannot upgrade this library. A supported library version and directory layout are required.",
                    );
                }
                // Saved Feed data goes through DOMPurify, which needs a window.
                let version = library::LibraryManifest::read(data_dir)
                    .unwrap_or_else(|error| die(error))
                    .and_then(|manifest| manifest.format_version());
                if version.is_none_or(|version| version < library::LibraryVersion::new(0, 37)) {
                    die(
                        "The CLI cannot upgrade this library. Open it in the Xaga app and upgrade it there.",
                    );
                }
            };
            check_supported();
            let location = LibraryLocation::local(data_dir);
            let lock = library::acquire_lock(&location).unwrap_or_else(|| die("Could not acquire the library write lock. Close other Xaga instances and retry."));
            check_supported();
            let report = upgrade_library(
                &location,
                &lock,
                target,
                &async |_| Err("only the Xaga app can sanitize Feed data".into()),
                |_| {},
            )
            .await;
            println!(
                "library upgrade: {} converted, {} unchanged, {} cache entries reconciled, {} errors",
                report.converted,
                report.unchanged,
                report.reconciled,
                report.errors.len()
            );
            for error in &report.errors {
                eprintln!("  {error}");
            }
            if !report.errors.is_empty() {
                die("Library upgrade incomplete. Resolve the errors and rerun the same command.");
            }
            if !report.skipped.is_empty() {
                println!(
                    "Not converted, because an article or annotation in the file has a `comment` property beside `note`, or one that is not text:"
                );
                for file in &report.skipped {
                    println!("  {file}");
                }
            }
            println!("Library upgrade complete.");
        }
    }
}
