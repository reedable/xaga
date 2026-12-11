pub(crate) mod annotations;
pub mod articles;
pub mod bookmarks;
pub mod embeddings;
pub mod entries;
pub(crate) mod feed_ingest;
pub mod feeds;
pub mod library;
pub(crate) mod loader_capture;
pub mod pins;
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
    "set_article_note",
    "set_article_trashed",
    "empty_trash",
    "create_article",
    "add_annotation",
    "replace_annotation",
    "remove_annotation",
    "mark_entry_read",
    "mark_entries_read",
    "mark_entry_unread",
    "add_feed",
    "refresh_all_feeds",
    "update_feed_settings",
    "remove_feed",
    "set_feed_pinned",
    "create_topic",
    "create_topic_with_member",
    "save_topic",
    "delete_topic",
    "add_topic_entity",
    "remove_topic_entity",
    "set_topic_pinned",
    "set_entry_pinned",
    "set_pin",
    "organize_pins",
    "edit_smart_folder",
    "add_bookmark",
    "remove_bookmark",
    "reset_embeddings",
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
            | "list_annotations"
            | "get_all_entities_counts"
            | "set_feed_pinned"
            | "set_topic_pinned"
            | "list_sites"
            | "list_site_entries"
            | "create_topic"
            | "create_topic_with_member"
            | "save_topic"
            | "list_topics"
            | "read_topic"
            | "delete_topic"
            | "add_topic_entity"
            | "remove_topic_entity"
            | "list_topic_entities"
            | "list_entry_topics"
            | "rank_topics_by_entity"
            | "search_by_entity"
            | "search_by_text"
            | "search_similar_topics"
            | "reset_embeddings"
            | "set_entry_pinned"
            | "list_pinned_entries"
            | "read_article_scope"
            | "list_pins"
            | "set_pin"
            | "organize_pins"
            | "list_tags"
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
        assert!(is_invoke_allowed("loader-7", "receive_favicon"));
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
            assert!(!is_invoke_allowed(label, "receive_favicon"));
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
        assert!(is_invoke_allowed("main", "set_article_note"));
        assert!(!is_invoke_allowed("loader", "set_article_note"));
        assert!(is_write_refused("set_article_note", true));
        assert!(!is_write_refused("set_article_note", false));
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
            "list_annotations",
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

/// Only startup, settings, and explicit conversion operations are available
/// until the old directory layout has been converted and the app restarted.
pub(crate) fn is_layout_gate_allowed(command: &str) -> bool {
    matches!(
        command,
        "quit_app"
            | "get_library"
            | "get_library_status"
            | "get_library_upgrade"
            | "is_library_read_only"
            | "start_library_upgrade"
            | "restart_after_library_upgrade"
            | "set_library"
            | "embedding_startup_state"
            | "take_ui_errors"
            | "retain_error_notification"
            | "read_error_console"
            | "open_error_console"
            | "get_article_diagnostic"
            | "set_find_enabled"
            | "set_shortcuts_menu"
    ) || crate::command_policy::SETTINGS_COMMANDS.contains(&command)
}

#[cfg(test)]
mod layout_gate_tests {
    #[test]
    fn gate_allows_conversion_and_exit_but_refuses_library_browsing() {
        for command in [
            "get_library_status",
            "start_library_upgrade",
            "get_library_upgrade",
            "set_library",
            "quit_app",
            "get_theme",
        ] {
            assert!(super::is_layout_gate_allowed(command), "{command}");
        }
        for command in [
            "continue_library_read_only",
            "read_article",
            "list_feeds",
            "list_topics",
            "read_entry_images",
            "list_all_entities",
            "create_article",
        ] {
            assert!(!super::is_layout_gate_allowed(command), "{command}");
        }
    }
}
