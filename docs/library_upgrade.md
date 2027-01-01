# Upgrading a library

A library records the format of its saved data. Xaga changes that format only
when you explicitly upgrade the library. Opening a library never upgrades it.

## Library versions

A library version is the `major.minor` part of an Xaga version. Patch and
prerelease suffixes are not part of it. For example, Xaga `1.4.2` and
`1.4.0-dev` both use library version `1.4`. Each library stores its own version
in `metadata/library.yaml`, and an empty folder is initialized at the version of
the app that opens it.

Every change to what a library stores gets a new minor version, including a
change that only adds optional data and rewrites no existing file.

## Opening a library

The app compares the stored version with its own:

| Library state                                          | What the app offers                       |
| ------------------------------------------------------ | ----------------------------------------- |
| Same version                                           | Normal use, if it can take the write lock |
| Supported older version or resumable upgrade           | **Backup and Upgrade** or **Upgrade**     |
| Newer version or upgrade target                        | **Upgrade Xaga**                          |
| Version 0.17 or earlier, unknown version or old layout | **Quit**                                  |

Supported libraries can usually be browsed read-only during a version mismatch
or when another process holds the write lock.

## What an upgrade does

The version of the app or CLI you run is the target. The CLI can only upgrade a library
that is already at 0.37 or later. An older one needs the app:

1. It takes the exclusive library write lock.
2. It records the target in `library.yaml` as a pending upgrade, keeping the last
   completed version.
3. It runs the conversions that the completed version still needs, in one pass to
   the target. There is no need to install the versions in between. Some upgrades
   only validate stored data; others move or rewrite files and update the cache.
4. After every conversion and cache update succeeds, it records the target as the
   completed version and removes the pending upgrade.

Conversions replace each file they rewrite atomically and keep unrelated content.
Rewritten fields can change formatting, and converting an article from an old
format also removes unsupported `images` frontmatter. Upgrading does not require
or download an embedding model.

## Files that are not converted

The upgrade to 0.35 renames the `note` property of articles and annotations to
`comment`. It leaves an article file as it is when an article or annotation in it already
has a `comment` property that conflicts. The upgrade still completes, and lists these
files. Edit them in another editor to keep the comment you want under `comment`. Xaga no
longer reads `note`, and it cannot open an article whose `comment` is not text.

## Titles with special characters

The upgrade to 0.36 changes how article titles, Feed names and Feed descriptions are saved.
Characters such as `<` and `&` are saved as `&lt;` and `&amp;`, and Xaga shows them as before.
Until you upgrade, a title such as `Using the <canvas> element` can be shown without its
`<canvas>` part.

## Scripts in Feed data and special characters in your text

The upgrade to 0.37 removes scripts and other unsafe content from the summaries, authors and
article content that Feeds sent before Xaga cleaned them on arrival. It also changes how the
text you type is saved: comments, annotations, Topics, and the names of Tags, Smart Folders
and folders in Favorites. `<` is saved as `&lt;`, and Xaga shows your text exactly as you
typed it.

After the upgrade, Xaga processes the articles whose text changed again, once, for similarity
and Topics.

If this upgrade is interrupted, do not edit the library in another program before you retry
it. The retry can overwrite those edits.

## Failure and retry

Independent files continue converting when one fails, while a failure that other
work depends on stops the upgrade. Either way, the upgrade stays pending and the
errors are reported. Resolve them and upgrade again. Because the completed version
has not changed, the retry applies the same conversions and keeps work already
done. The same is true after an interruption.

You can retry with the same version of Xaga or a newer one, which raises the
pending target. An older version cannot lower it.

## Returning to an earlier version

There is no downgrade. An older Xaga cannot edit an upgraded library. To go back,
restore the complete backup you made before upgrading.

## Upgrade in Xaga

1. Close other Xaga windows using the library.
2. Open the library and read the target version. The dialog appears before model
   initialization or download. **Continue Read-Only** lets you browse supported
   libraries. The lock at the top of the sidebar reopens the dialog.
3. Choose **Backup and Upgrade** to create a backup before conversion, or choose
   **Upgrade** if you have already made a backup.
4. Keep Xaga open while it reports progress. After success, Xaga restarts and
   checks the same library’s version and write lock again. If some files were not
   converted, Xaga lists them and waits for you to choose **Restart Xaga**.

**Backup and Upgrade** asks where to keep the backup, then saves a compressed archive
there. It starts in the folder that holds the library. Choose a folder outside the
library. Canceling starts neither the backup nor the upgrade.
For example, `MyLibrary-0.123-20261217_090000.tgz` uses the library’s version from
before the upgrade and the local date and time. It extracts to one folder named
`MyLibrary-0.123-20261217_090000`. The backup excludes `.xaga`, which contains
the index files. Those files can be rebuilt. The archive skips symbolic links,
special files, and unreadable files.

A backup error leaves conversion untouched. Resolve the problem and choose
**Backup and Upgrade** again. An existing archive with the same name is
preserved. A file ending in `.tgz.wip` has not been published and is left in place
after a failure or interruption. An archive made on retry may contain changes
from the earlier attempt and restores the same pending upgrade state.

If conversion fails, inspect **Upgrade problems**, resolve the reported problems,
and choose **Retry Library Upgrade** or **Backup and Upgrade**.

**Upgrade Xaga** opens the
[Xaga Releases page](https://github.com/reedable/xaga/releases) in your default
browser.

Restart failure is reported separately from conversion success. Choose
**Restart Xaga** again or close and reopen the same library. Xaga attempts to
restore read-only database access before restarting, so failed conversion or
restart can retain counts and memberships. If recovery fails, it identifies the
unavailable features and hides unknown counts.

## Upgrade from the CLI

The CLI cannot upgrade a library older than 0.37, because that upgrade needs a window of the
Xaga app. It leaves the library unchanged and tells you to [use the app](#upgrade-in-xaga).

For a newer library:

Close other library users, back up the library, and run the CLI matching
your destination app version:

```sh
xaga-cli --data-dir /path/to/library library upgrade
```

Wait for completion before reopening the library. Failures exit nonzero; resolve
the errors and rerun the command.

To see a library's completed version and any pending target without changing it,
run:

```sh
xaga-cli --data-dir /path/to/library library info
```

## Related design

- [Library version metadata](architecture/library/library_version.md) defines the
  manifest and the app's upgrade behavior.
- [Crash consistency](architecture/runtime/crash_consistency.md#article-reading-state-and-explicit-library-upgrades)
  describes how conversion survives interruption.
