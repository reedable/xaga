pub(crate) mod annotations;
pub mod articles;
pub mod bookmarks;
pub mod embeddings;
pub mod entries;
pub mod favorites;
pub(crate) mod feed_ingest;
pub mod feeds;
pub(crate) mod index_rebuild;
pub mod library;
pub(crate) mod loader_capture;
pub mod settings;
pub mod sites;
pub mod smart_folders;
pub mod tags;
pub mod topics;

#[cfg(test)]
use crate::command_policy::TRUSTED_WINDOW_LABELS;
pub(crate) use crate::command_policy::is_invoke_allowed;

/// Commands that write to the open library (`.md` entity files and/or LanceDB). A
/// read-only instance — one that did not win the library lock at startup — has these
/// rejected centrally in the global invoke handler with a typed `library:read-only` error, the
/// same single-choke-point pattern as [`is_invoke_allowed`]. Account/app-scoped writes
/// (`set_library`, `settings::set_*`) are NOT library writes and are not listed.
/// `read_article` is not listed either: its incidental mark-read write is skipped
/// in-command on a read-only instance so reading stays seamless.
pub(crate) const WRITE_COMMANDS: &[&str] = &[
    "set_document_indexing",
    "set_reading_history_enabled",
    "clear_reading_history",
    "edit_history_navigation",
    "create_tag",
    "rename_tag",
    "merge_tags",
    "delete_tag",
    "set_entry_tag",
    "set_annotation_tag",
    "save_article",
    "set_article_comment",
    "set_article_trashed",
    "empty_trash",
    "create_article",
    "add_annotation",
    "replace_annotation",
    "delete_annotation",
    "mark_entry_read",
    "mark_entries_read",
    "mark_entry_unread",
    "clear_imported",
    "add_feed",
    "refresh_all_feeds",
    "update_feed_settings",
    "delete_feed",
    "create_topic",
    "save_topic",
    "delete_topic",
    "set_favorite",
    "organize_favorites",
    "edit_smart_folder",
    "add_bookmark",
    "delete_bookmark",
    "rebuild_index",
];

/// Commands that iOS refuses at the same gate: it never upgrades the library,
/// loads web pages, or downloads the search model.
pub(crate) const DESKTOP_ONLY_COMMANDS: &[&str] = &[
    "start_library_upgrade",
    "restart_after_library_upgrade",
    "load_article",
    "recover_entry_images",
    "request_model_download",
];

/// The library-write gate's decision: refuse `command` iff this instance is read-only AND
/// the command writes to the library. Enforced once in the global invoke handler.
pub(crate) fn is_write_refused(command: &str, is_library_read_only: bool) -> bool {
    is_library_read_only && WRITE_COMMANDS.contains(&command)
}

/// The library writer, or [`AppError::ReadOnly`]. A write command's body calls this to
/// get the writer through which every `.md` write flows. The IPC gate already refuses write
/// commands on a read-only instance, so reaching the `None` case here is defense in depth.
pub(crate) fn require_writer(
    state: &crate::AppState,
) -> Result<xaga_core::library_writer::LibraryWriter, crate::error::AppError> {
    state.writer().ok_or(crate::error::AppError::ReadOnly)
}

pub(crate) fn requires_document_indexing(command: &str) -> bool {
    matches!(
        command,
        "request_model_download"
            | "get_all_entities_counts"
            | "list_sites"
            | "list_site_entries"
            | "create_topic"
            | "save_topic"
            | "list_topics"
            | "read_topic"
            | "delete_topic"
            | "list_topic_entities"
            | "list_similar_topics"
            | "search_by_entity"
            | "search_by_text"
            | "search_similar_topics"
            | "rebuild_index"
            | "estimate_index_rebuild"
            | "list_favorite_entries"
            | "read_article_scope"
            | "list_favorites"
            | "count_folders"
            | "list_folder_entities"
            | "set_favorite"
            | "organize_favorites"
            | "create_tag"
            | "read_tag_status"
            | "rename_tag"
            | "merge_tags"
            | "delete_tag"
            | "read_entry_tags"
            | "read_annotation_tags"
            | "set_annotation_tag"
            | "set_entry_tag"
            | "list_tag_entities"
            | "count_tag_unread"
            | "count_tags"
            | "count_history_entries"
            | "match_library"
    )
}

pub(crate) fn parse_entity_filter(
    entity_filter: Option<String>,
) -> Result<xaga_core::types::EntityFilter, String> {
    entity_filter
        .as_deref()
        .map(|s| s.parse::<xaga_core::types::EntityFilter>())
        .transpose()
        .map_err(|e| e)?
        .map_or(Ok(Default::default()), Ok)
}

pub(crate) fn parse_entity_sort(
    sort: Option<String>,
) -> Result<xaga_core::types::EntitySort, String> {
    sort.as_deref()
        .map(|s| s.parse::<xaga_core::types::EntitySort>())
        .transpose()
        .map_err(|e| e)?
        .map_or(Ok(Default::default()), Ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_windows_may_call_only_loader_commands() {
        assert!(is_invoke_allowed("loader-7", "receive_html"));
        assert!(is_invoke_allowed("loader-7", "capture_and_close_loader"));
        // Loader content must not reach the main command surface.
        assert!(!is_invoke_allowed("loader-7", "read_article"));
        assert!(!is_invoke_allowed("loader-7", "read_entry_images"));
        assert!(!is_invoke_allowed("loader-7", "set_library"));
        assert!(!is_invoke_allowed("loader-7", "get_library"));
        for command in [
            "create_article_diagnostic",
            "get_article_diagnostic",
            "add_article_diagnostic_event",
        ] {
            assert!(!is_invoke_allowed("loader-7", command));
            assert!(is_invoke_allowed("main", command));
        }
        assert!(is_invoke_allowed("loader-7", "add_loader_diagnostic_event"));
        assert!(!is_invoke_allowed("main", "add_loader_diagnostic_event"));
    }

    #[test]
    fn trusted_windows_may_call_everything_except_loader_commands() {
        for label in TRUSTED_WINDOW_LABELS {
            assert!(is_invoke_allowed(label, "read_article"));
            assert!(is_invoke_allowed(label, "set_library"));
            // The UI must never invoke a loader callback.
            assert!(!is_invoke_allowed(label, "receive_html"));
        }
    }

    #[test]
    fn unknown_windows_are_denied_by_default() {
        assert!(!is_invoke_allowed("evil", "read_article"));
        assert!(!is_invoke_allowed("evil", "receive_html"));
        assert!(!is_invoke_allowed("", "get_library"));
    }

    #[test]
    fn article_comment_write_requires_trusted_window_and_writable_library() {
        assert!(is_invoke_allowed("main", "set_article_comment"));
        assert!(!is_invoke_allowed("loader", "set_article_comment"));
        assert!(is_write_refused("set_article_comment", true));
        assert!(!is_write_refused("set_article_comment", false));
    }

    #[test]
    fn read_only_instance_refuses_every_write_command_and_nothing_else() {
        for command in WRITE_COMMANDS {
            assert!(
                is_write_refused(command, true),
                "{command} must be refused when read-only"
            );
            assert!(
                !is_write_refused(command, false),
                "{command} must pass on the writer instance"
            );
        }
        // Read commands pass regardless of mode.
        for command in [
            "read_article",
            "find_article",
            "read_tag_status",
            "list_feeds",
        ] {
            assert!(!is_write_refused(command, true));
        }
        // Account/app-scope commands are not library writes and must never be gated:
        // `set_library` must work FROM a read-only instance (it is how one becomes the
        // writer of a different library), and settings/mode reads are process-local.
        for command in [
            "set_library",
            "quit_app",
            "get_library",
            "is_library_read_only",
            "set_theme",
        ] {
            assert!(
                !is_write_refused(command, true),
                "{command} is not a library write and must not be gated"
            );
        }
    }

    #[test]
    fn import_limit_commands_are_trusted_account_settings() {
        for command in [
            "get_import_max_bytes",
            "set_import_max_bytes",
            "get_fetch_settings",
            "set_fetch_setting",
        ] {
            assert!(is_invoke_allowed("settings", command));
            assert!(is_invoke_allowed("main", command));
            assert!(!is_invoke_allowed("loader-7", command));
            assert!(!is_invoke_allowed("unknown", command));
            assert!(!is_write_refused(command, true));
        }
    }

    #[test]
    fn read_article_is_not_a_gated_write_command() {
        // Its incidental mark-read write no-ops in-command on a read-only instance
        // (reading stays seamless), so gating it here would break reads.
        assert!(!WRITE_COMMANDS.contains(&"read_article"));
    }
}

/// Startup and settings commands available when the selected library cannot open.
pub(crate) fn is_library_open_gate_allowed(command: &str) -> bool {
    matches!(
        command,
        "quit_app"
            | "get_library"
            | "get_library_status"
            | "get_library_upgrade"
            | "list_copied_libraries"
            | "is_library_read_only"
            | "embedding_startup_state"
            | "get_index_status"
            | "take_ui_errors"
            | "retain_error_notification"
            | "read_error_console"
            | "open_error_console"
            | "get_article_diagnostic"
            | "set_find_enabled"
            | "set_history_navigation"
            | "set_favorites_menu"
    ) || crate::command_policy::SETTINGS_COMMANDS.contains(&command)
        // The only way out of a library that cannot be opened on iOS.
        || (cfg!(mobile) && command == "set_library")
}

#[cfg(test)]
mod library_open_gate_tests {
    #[test]
    fn gate_allows_exit_and_refuses_library_operations() {
        for command in [
            "get_library_status",
            "get_library_upgrade",
            "get_index_status",
            "quit_app",
            "get_theme",
        ] {
            assert!(super::is_library_open_gate_allowed(command), "{command}");
        }
        for command in [
            "start_library_upgrade",
            "restart_after_library_upgrade",
            "set_library",
            "continue_library_read_only",
            "read_article",
            "list_feeds",
            "list_topics",
            "read_entry_images",
            "list_all_entities",
            "create_article",
        ] {
            assert!(!super::is_library_open_gate_allowed(command), "{command}");
        }
    }
}
