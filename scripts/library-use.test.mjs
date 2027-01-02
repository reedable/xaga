import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import test from "node:test";

// A library switch waits for every command that holds a `LibraryUse`. A command without
// one could start in one library and save in the next.
const commands = new URL("../src-tauri/src/commands/", import.meta.url);

/** Commands that must not hold back a switch, and why. */
const exempt = {
  set_library: "waits for the uses itself",
  load_article: "can wait for the user in a website window; it saves nothing",
  request_model_download: "the search model does not belong to a library",
  start_library_upgrade: "a switch is refused while it runs",
  restart_after_library_upgrade: "a switch is refused until the restart",
  list_copied_libraries: "does not read the open library",
};

/** The async commands in `source` that can wait, use app state and lack the argument. */
function findUnguarded(source) {
  const missing = [];
  const pattern =
    /#\[tauri::command[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))? )?async fn (\w+)/g;
  for (const match of source.matchAll(pattern)) {
    const body = source.slice(
      match.index,
      source.indexOf("\n}\n", match.index)
    );
    const parameters = body.slice(0, body.indexOf("{\n"));
    if (
      body.includes(".await") &&
      parameters.includes("AppState>") &&
      !parameters.includes("LibraryUse")
    )
      missing.push(match[1]);
  }
  return missing;
}

test("the guard finds a command that can wait without holding the library", () => {
  const command = (parameters, body) =>
    `#[tauri::command]\npub async fn save(${parameters}) -> R {\n    ${body}\n}\n`;
  const state = "state: State<'_, AppState>";
  assert.deepEqual(findUnguarded(command(state, "f().await")), ["save"]);
  assert.deepEqual(findUnguarded(command(state, "f()")), []);
  assert.deepEqual(
    findUnguarded(command(`_library: LibraryUse, ${state}`, "f().await")),
    []
  );
});

test("every command that uses the library holds back a library switch", async () => {
  const missing = [];
  for (const name of await readdir(commands))
    missing.push(
      ...findUnguarded(await readFile(new URL(name, commands), "utf8"))
    );
  assert.deepEqual(
    missing.filter((name) => !(name in exempt)),
    []
  );
});
