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

| Library state                                       | What the app offers                       |
| --------------------------------------------------- | ----------------------------------------- |
| Same version                                        | Normal use, if it can take the write lock |
| Older version, or no version recorded               | **Upgrade**                               |
| Unfinished upgrade to this version or older         | **Upgrade**                               |
| Newer version, or unfinished upgrade to a newer one | **Upgrade Xaga**                          |
| Unreadable or malformed version metadata            | An explanation of the error               |

In every state other than normal use, Xaga makes no ordinary writes to the
library. You can usually browse it read-only. An upgrade that moves files must
finish before you can browse; the move to the `metadata/` and `.xaga/`
[directory layout](architecture/library/library_layout.md) is one.

## What an upgrade does

The app and the CLI run the same conversion, and the version of the app or CLI
you run is the target:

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

1. Back up the entire library folder and close other Xaga windows.
2. Open the library. A read-only explanation appears before model initialization
   or download. For an old directory layout, choose **Upgrade**, **Choose another Library**,
   or **Quit**. Conversion must finish before browsing; **Continue read-only**
   remains available for compatible new-layout libraries when applicable. The sidebar's **Read-only** button reopens this
   dialog.
3. Read the target version and backup instructions before choosing **Upgrade**.
4. Keep Xaga open while it reports conversion and cache reconciliation progress.
   Closing Xaga cannot roll back committed changes.
5. After success, Xaga restarts and reopens the same library. Startup checks its
   version and write lock again; another writer can keep it read-only.

If conversion fails, inspect **Upgrade problems**, resolve the reported problems,
and choose **Retry Library Upgrade**.

**Upgrade Xaga** opens the
[Xaga Releases page](https://github.com/reedable/xaga/releases) in your default
browser.

Restart failure is reported separately from conversion success. Choose
**Restart Xaga** again or close and reopen the same library. Xaga attempts to
restore read-only database access before restarting, so failed conversion or
restart can retain counts and memberships. If recovery fails, it identifies the
unavailable features; unknown counts are hidden and Topic membership offers
**Retry** rather than displaying unchecked Topics.

## Upgrade from the CLI

Close other library users, back up the complete library, and run the CLI matching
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
