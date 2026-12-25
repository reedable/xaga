mod cmd;
mod settings;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "xaga-cli",
    about = "Headless Xaga PKM tool",
    version,
    arg_required_else_help = true
)]
struct Cli {
    /// Override data directory (also: $XAGA_DATA_DIR, or set via `config set data-dir`)
    #[arg(long, env = "XAGA_DATA_DIR")]
    data_dir: Option<PathBuf>,

    /// Report summary repairs without writing changes
    #[arg(long, global = true)]
    dry_run: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Manage RSS/Atom feeds
    Feeds(cmd::feeds::FeedsArgs),
    /// Read saved articles
    Articles(cmd::articles::ArticlesArgs),
    /// Manage topics
    Topics(cmd::topics::TopicsArgs),
    /// Manage bookmarks
    Bookmarks(cmd::bookmarks::BookmarksArgs),
    /// Query the embeddings index
    Embeddings(cmd::embeddings::EmbeddingsArgs),
    /// Manage the library storage format
    Library(cmd::library::LibraryArgs),
    /// Read or write ~/.xagarc
    Config(cmd::config::ConfigArgs),
}

// ── Entry point ───────────────────────────────────────────────────────────────

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    if cli.dry_run && !supports_dry_run(&cli.command) {
        die("--dry-run is supported only for articles repair-summaries");
    }
    let rc = settings::load();
    let data_dir = settings::resolve_data_dir(cli.data_dir, &rc);

    if !matches!(&cli.command, Command::Library(_) | Command::Config(_)) {
        let status = xaga_core::library::LibraryStatus::read(
            &data_dir,
            cmd::library::application_version(),
            false,
        );
        if status.open_blocked {
            die(
                "This Xaga version cannot open this library. A supported library version and directory layout are required.",
            );
        }
    }

    match cli.command {
        Command::Feeds(args) => cmd::feeds::handle(args.subcommand, &data_dir).await,
        Command::Articles(args) => {
            cmd::articles::handle(args.subcommand, &data_dir, cli.dry_run).await
        }
        Command::Topics(args) => cmd::topics::handle(args.subcommand, &data_dir).await,
        Command::Bookmarks(args) => cmd::bookmarks::handle(args.subcommand, &data_dir).await,
        Command::Embeddings(args) => cmd::embeddings::handle(args.subcommand, &data_dir).await,
        Command::Library(args) => cmd::library::handle(args.subcommand, &data_dir).await,
        Command::Config(args) => cmd::config::handle(args.subcommand, &rc, &data_dir),
    }
}

fn supports_dry_run(command: &Command) -> bool {
    matches!(
        command,
        Command::Articles(cmd::articles::ArticlesArgs {
            subcommand: cmd::articles::ArticlesCommand::RepairSummaries,
        })
    )
}

pub(crate) fn die(e: impl std::fmt::Display) -> ! {
    eprintln!("error: {e}");
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from([&["xaga-cli"], args].concat())
    }

    #[test]
    fn image_cleanup_is_not_a_cli_command() {
        for args in [vec!["images"], vec!["images", "gc"]] {
            let error = parse(&args).err().unwrap();
            assert_eq!(error.kind(), clap::error::ErrorKind::InvalidSubcommand);
        }
    }

    #[test]
    fn dry_run_is_limited_to_summary_repair() {
        for args in [
            ["--dry-run", "articles", "repair-summaries"],
            ["articles", "repair-summaries", "--dry-run"],
        ] {
            let cli = parse(&args).unwrap();
            assert!(cli.dry_run && supports_dry_run(&cli.command));
        }
        for args in [["articles", "list"], ["embeddings", "reset"]] {
            assert!(!supports_dry_run(&parse(&args).unwrap().command));
        }
    }
}
