# Library upgrade verification

Automated checks cover interrupted file/store/cache checkpoints, mixed-file
failures, retries using a newer target, reader restoration, settings/spawn
failures, and a subprocess reopening the saved library under normal lock checks.
Browser tests cover the startup choice, operation states, availability feedback,
keyboard access, narrow layouts, and both themes without prescribing UI wording.

The desktop smoke test supplements those checks. Use disposable copies of
libraries; retain their complete backups and note the app version and OS.

1. Open a library at version 0.17 or earlier, then one with no readable version.
   Confirm the explanation appears before model startup and offers only **Quit**.
   Escape and backdrop clicks leave the dialog open. Separately open a supported
   library under another writer’s lock and confirm **Continue Read-Only** permits
   browsing.
2. Open a fresh, supported older copy and choose **Backup and Upgrade**. Confirm
   a folder picker opens in the folder that holds the library, and that canceling it
   starts nothing. Choose a folder inside the library and confirm that Xaga refuses it
   and asks again. Choose another folder. Confirm backup progress appears before
   conversion and the completed archive is in the chosen folder. Extract it and verify the folder name contains the original
   version and local timestamp, saved files are present, and `.xaga` is absent.
   After restart, verify the same library opens and saved reading state, colors,
   annotations, favorites, and tags are present. For a library with manual Topic
   assignments, verify the migrated tags identify the assigned items.
3. Repeat and choose a folder where you cannot create a file.
   Confirm the backup fails, the dialog allows retry and other actions, and the
   library version and pending target are unchanged. On a machine without an
   installed model, verify that a supported upgrade can run without a download.
4. Open a disposable new-layout library with a newer completed version or future pending
   target. Choose **Upgrade Xaga** and verify the default browser opens
   `https://github.com/reedable/xaga/releases`. No conversion should start.
5. Repeat the dialog and badge checks in light and dark themes and a narrow window.

Record pass/fail for each step. For a failure, include the action, visible result,
app version, OS, and whether reopening recovers. Native failure injection remains
an automated responsibility; the smoke test does not replace it.
