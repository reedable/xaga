import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";

test("relaunches only a development session that asks to restart", (t) => {
  const directory = mkdtempSync(join(tmpdir(), "xaga-tauri-launcher-"));
  t.after(() => rmSync(directory, { force: true, recursive: true }));
  const launcher = join(directory, "tauri.mjs");
  copyFileSync(new URL("./tauri.mjs", import.meta.url), launcher);
  const cli = join(directory, "node_modules", "@tauri-apps", "cli");
  mkdirSync(cli, { recursive: true });
  writeFileSync(
    join(cli, "tauri.js"),
    `const fs = require("node:fs");
    const [command, ...args] = process.argv.slice(2);
    console.log(JSON.stringify([command, ...args]));
    if (command === "dev" && !fs.existsSync("restarted")) {
      fs.writeFileSync("restarted", "");
      process.exit(Number(process.env.XAGA_DEV_RESTART_CODE));
    }
    process.exit(command === "dev" ? 2 : 75);`
  );

  const run = (args) =>
    spawnSync(process.execPath, [launcher, ...args], {
      cwd: directory,
      encoding: "utf8",
      timeout: 5000,
    });

  const dev = run(["dev", "--no-watch"]);
  assert.ifError(dev.error);
  assert.equal(dev.status, 2, dev.stderr);
  assert.deepEqual(dev.stdout.trim().split("\n"), [
    '["dev","--no-watch"]',
    "Relaunching Xaga with the selected library.",
    '["dev","--no-watch"]',
  ]);

  const build = run(["build", "--no-bundle"]);
  assert.ifError(build.error);
  assert.equal(build.status, 75, build.stderr);
  assert.equal(build.stdout.trim(), '["build","--no-bundle"]');
});
