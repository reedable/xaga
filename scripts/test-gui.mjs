import { spawn, spawnSync } from "node:child_process";
import { setTimeout as delay } from "node:timers/promises";

if (process.platform !== "darwin") {
  console.error(
    "The native WebKit suite requires macOS with a desktop session."
  );
  process.exit(1);
}

function run(command, args, extraEnv = {}) {
  console.log(`\n> ${command} ${args.join(" ")}`);
  const result = spawnSync(command, args, {
    stdio: "inherit",
    env: { ...process.env, ...extraEnv },
  });
  if (result.error) console.error(result.error.message);
  if (result.status !== 0) process.exit(result.status ?? 1);
}

function nativeTest(name, env = {}) {
  run("cargo", ["test", "-p", "xaga", "--test", name, "--locked"], env);
}

for (const name of [
  "main_window_layout",
  "full_screen_buttons",
  "window_shutdown",
  "app_menus_theme",
  "error_console_window",
  "favorites_menu",
  "library_menu",
  "collection_filter_menu",
  "webview_policy",
  "website_data_webview",
  "ui_network_webview",
  "loader_loopback_webview",
  "feed_navigation_webview",
  "loader_lifecycle_webview",
  "loader_missing_load_event_webview",
  "model_download_webview",
  "persisted_resources_webview",
]) {
  nativeTest(name);
}

// These two load their pages from the Vite server.
const vite = spawn(
  process.execPath,
  ["node_modules/vite/bin/vite.js", "--host", "127.0.0.1", "--port", "1422"],
  { stdio: "inherit" }
);
process.on("exit", () => vite.kill());
while (!(await fetch("http://127.0.0.1:1422/").catch(() => null))?.ok) {
  if (vite.exitCode !== null) process.exit(vite.exitCode || 1);
  await delay(100);
}
nativeTest("feed_refresh_webview");
nativeTest("feed_refresh_webview", { XAGA_TEST_FEED_SETTINGS_ONLY: "1" });
nativeTest("interactive_read_state_webview", {
  XAGA_TEST_INTERACTIVE_READ_STATE_WEBVIEW: "1",
});
vite.kill();

run("npm", ["run", "ui:build"]);
run("cargo", [
  "test",
  "-p",
  "xaga",
  "--features",
  "tauri/custom-protocol",
  "--test",
  "article_processor_webview",
  "--test",
  "saved_favicon_webview",
  "--test",
  "hidden_window_activation",
  "--locked",
]);

run(process.execPath, ["scripts/verify-svg-webview.mjs"]);
nativeTest("persisted_resources_webview", { XAGA_PERSISTED_IMAGE: "avif" });

for (const scenario of [
  "icon",
  "image",
  "image-attachment",
  "malformed-image-attachment",
  "image-document",
  "svg",
  "svg-document",
  "svg-icon-document",
  "avif",
  "avif-document",
  "avif-icon-document",
  "animated-avif",
  "animated-avif-document",
  "animated-avif-icon-document",
  "pdf",
  "invalid-pdf",
  "favicon-pdf",
  "html",
  "blob-pdf",
]) {
  nativeTest("resource_download_webview", {
    XAGA_DOWNLOAD_SMOKE_CASE: scenario,
  });
}

console.log("\nThe fingerprint probe opens a local page in Safari.");
nativeTest("fingerprint_webview");
