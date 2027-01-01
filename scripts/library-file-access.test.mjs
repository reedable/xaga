import assert from "node:assert/strict";
import { readdir, readFile } from "node:fs/promises";
import { test } from "node:test";

const core = new URL("../crates/xaga-core/src/", import.meta.url);

// Files that may access the file system directly, and why.
const exempt = [
  "fs.rs", // owns file access for the rest of the crate
  "embeddings/model.rs", // model files, which are not in a library
  "embeddings/db/lifecycle.rs", // index files, which are always on this device
  "library/backup.rs", // archives a library under its lock
  "library/layout.rs", // converts older libraries
  "library/upgrade.rs", // converts older libraries
  "library/upgrade/", // converts older libraries
];

const directAccess = [
  /\b(?:std::|tokio::)?fs::(?:read|read_to_string|read_dir|write|rename|remove_file|remove_dir|remove_dir_all|create_dir|create_dir_all|metadata|symlink_metadata|hard_link|copy|try_exists|File|OpenOptions)\b/,
  /\bFile::(?:open|create|options)\b/,
  /\bOpenOptions::new\b/,
  /\.(?:exists|is_file|is_dir|try_exists|metadata|symlink_metadata|read_dir)\(\)/,
];

// `crate::fs::…` and an imported shared function are the intended route.
const withoutSharedAccess = (source) =>
  source
    .replace(/\/\/.*$/gm, "")
    .replace(/\bcrate::fs::\w+/g, "")
    // Type checks on a directory entry or metadata that is already in hand.
    .replace(
      /\b(?:file_type|kind|metadata)(?:\(\)\??)?\.is_(?:file|dir)\(\)/g,
      ""
    );

const withoutTests = (source) => {
  const start = source.search(
    /#\[cfg\((?:all\()?test\b[^\n]*\]\s*(?:pub(?:\(crate\))? )?mod \w+ \{/
  );
  return start < 0 ? source : source.slice(0, start);
};

const accessesFilesDirectly = (source) => {
  const code = withoutSharedAccess(withoutTests(source));
  return directAccess.some((pattern) => pattern.test(code));
};

async function* productionFiles(directory, prefix = "") {
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    const name = prefix + entry.name;
    if (entry.isDirectory()) {
      yield* productionFiles(new URL(`${entry.name}/`, directory), `${name}/`);
    } else if (
      entry.name.endsWith(".rs") &&
      !/(?:^|[/_])tests?(?:[/_.]|$)|scaling|interactive_burst/.test(name)
    ) {
      yield [name, new URL(entry.name, directory)];
    }
  }
}

test("the guard detects direct file access and allows the shared functions", () => {
  for (const source of [
    "std::fs::read_to_string(path)",
    "tokio::fs::try_exists(&path).await",
    "File::open(path)?",
    "if path.exists() {}",
  ]) {
    assert.ok(accessesFilesDirectly(source), source);
  }
  for (const source of [
    "crate::fs::read_md_capped(&path).await",
    "// std::fs::read(path)",
    "entry.file_type()?.is_file()",
    '#[cfg(test)]\nmod tests { fn f() { std::fs::read("x"); } }',
  ]) {
    assert.equal(accessesFilesDirectly(source), false, source);
  }
});

test("library files are accessed only through the shared file functions", async () => {
  const direct = [];
  for await (const [name, url] of productionFiles(core)) {
    const isExempt = exempt.some((path) =>
      path.endsWith("/") ? name.startsWith(path) : name === path
    );
    if (isExempt) continue;
    if (accessesFilesDirectly(await readFile(url, "utf8"))) direct.push(name);
  }
  assert.deepEqual(direct, []);
});
