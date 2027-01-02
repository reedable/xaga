# Xaga on iPad

These commands show the current worktree on an iPad.

## Browser preview

```sh
npm run ipad:preview
```

Open the address it prints in Safari on a device on the same network. The page is
the [browser capture](browser_capture.md): example articles, no library, and no
native code. It reloads when the interface changes.

The command serves on this Mac's local network address at port 1430. Pass another
with `npm run ipad:preview -- --host <address> --port <port>`. Anyone on that network
can open the page and read the worktree's source while it runs, so stop it on a
network you do not trust.

The command also prints how to allow the page through the Mac's firewall. macOS allows
a program rather than a port, so the steps allow Node on every port.

## Simulator

```sh
npm run ipad:simulator
```

This makes a debug build, installs it on the running iPad simulator, and opens it.
If none is running, it starts one on the newest iOS. Name another with
`npm run ipad:simulator -- --device "<name or identifier>"`. Installing over an
existing copy keeps the library inside it. Run the command again after a change;
the app does not reload by itself.

It needs Xcode with an iOS simulator, the `aarch64-apple-ios-sim` Rust target, and
the generated Xcode project. Git ignores that project, so run
`npm run tauri -- ios init` once in a new worktree.

The pinned `ort-sys` release has no ONNX Runtime library for iOS. The command
downloads the one published for a later `ort-sys` release, checks it against the
checksum in `scripts/ios-build.mjs`, and keeps it in `target/`.

## Your own iPad

```sh
npm run ipad:device
```

This makes a signed release build, installs it on the connected iPad, and opens it.
It needs the `aarch64-apple-ios` Rust target and, once:

- an Apple account signed in to Xcode's settings. A free account works, but the app
  stops opening after 7 days until it is installed again
- the iPad connected by cable, unlocked, and trusting this Mac
- Developer Mode turned on in the iPad's Privacy & Security settings

The app's ID is `app.xaga.dev`. Apple ties an ID to the account that first builds with
it, so this leaves `app.xaga` free for the account that publishes Xaga.

Pass `-- --device "<name>"` or `-- --team <team ID>` when there is more than one.
`-- --build-only` checks that the app builds for an iPad, without signing or
installing it.

In release builds, Xcode 27 hides Swift functions that Tauri calls
([tauri#16130](https://github.com/tauri-apps/tauri/issues/16130)).
`scripts/ios-build.mjs` works around it until Tauri and its plugins are upgraded.
