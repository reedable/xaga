import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import {
  contentIdentity,
  fileManifest,
  rustInputs,
  selectLicense,
  sha256,
  writeJson,
} from "./license-materials.mjs";
import {
  findBaseline,
  inspectAsset,
  needsFullCheck,
  validateMaterials,
  verifyPackages,
  verifyRetainedCompliance,
} from "./release-compliance.mjs";

function fixture(t) {
  const directory = mkdtempSync(join(tmpdir(), "xaga-license-test-"));
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  const app = join(directory, "Xaga.app");
  const material = join(app, "Contents/Resources/resources/compliance");
  mkdirSync(join(app, "Contents/MacOS"), { recursive: true });
  mkdirSync(join(material, "sources/mpl"), { recursive: true });
  writeFileSync(join(app, "Contents/MacOS/Xaga"), "fixture binary");
  writeFileSync(
    join(material, "sources/mpl/lib.rs"),
    "// MPL covered fixture source\n"
  );
  writeFileSync(
    join(material, "LICENSE.txt"),
    "Mozilla Public License Version 2.0 fixture"
  );
  writeFileSync(
    join(material, "SOURCE-INSTRUCTIONS.txt"),
    "Matching source is in sources/mpl under MPL-2.0."
  );
  const inventory = {
    schema: 1,
    target: "aarch64-apple-darwin",
    components: [
      {
        id: "cargo:fixture@1",
        source: "registry+fixture",
        content: contentIdentity(join(material, "sources/mpl")),
        license: "MPL-2.0",
        selected: ["MPL-2.0"],
        notices: ["LICENSE.txt"],
        sourceDirectory: "sources/mpl",
      },
    ],
  };
  writeJson(join(material, "inventory.json"), inventory);
  const refresh = () => {
    rmSync(join(material, "manifest.json"), { force: true });
    writeJson(join(material, "manifest.json"), fileManifest(material));
  };
  refresh();
  writeFileSync(join(directory, "Xaga.app.tar.gz"), "fixture archive");
  writeFileSync(join(directory, "Xaga.dmg"), "fixture disk image");
  const state = {
    mode: "rc",
    tag: "v1.0.0-rc.1",
    commit: "a".repeat(40),
    assets: ["Xaga.app.tar.gz", "Xaga.dmg"].map((name) => ({
      name,
      sha256: sha256(readFileSync(join(directory, name))),
    })),
  };
  const options = {
    verifier: "fixture-verifier",
    inspect: (_path, inspect) => inspect(app),
  };
  return {
    directory,
    app,
    material,
    state,
    inventory,
    options,
    refresh,
    verify: (extra = {}) =>
      verifyPackages(directory, state, { ...options, ...extra }),
  };
}
test("license choices preserve AND obligations and reject unresolved expressions", () => {
  assert.deepEqual(selectLicense("(MIT OR Apache-2.0) AND Unicode-3.0"), [
    "Apache-2.0",
    "Unicode-3.0",
  ]);
  assert.deepEqual(selectLicense("MIT/Apache-2.0"), ["Apache-2.0"]);
  assert.deepEqual(selectLicense("Apache-2.0 WITH LLVM-exception OR MIT"), [
    "MIT",
  ]);
  assert.deepEqual(selectLicense("Unknown OR MIT"), ["MIT"]);
  for (const value of [
    null,
    "",
    "Unknown",
    "MIT AND Unknown",
    "(MIT",
    "MIT OR",
    "MIT trailing",
    "MIT WITH",
  ])
    assert.throws(() => selectLicense(value));
});
test("Cargo traversal includes transitive normal dependencies and excludes dev/build roots", () => {
  const pkg = (name, source = "registry") => ({ id: name, name, source });
  const dep = (pkg, kind = null) => ({ pkg, dep_kinds: [{ kind }] });
  const m = {
    workspace_members: ["xaga", "core"],
    packages: [
      pkg("xaga", null),
      pkg("core", null),
      pkg("direct"),
      pkg("transitive"),
      pkg("dev"),
      pkg("build"),
    ],
    resolve: {
      nodes: [
        {
          id: "xaga",
          deps: [dep("core"), dep("dev", "dev"), dep("build", "build")],
        },
        { id: "core", deps: [dep("direct")] },
        { id: "direct", deps: [dep("transitive")] },
        { id: "transitive", deps: [] },
      ],
    },
  };
  assert.deepEqual(
    rustInputs(m).map((p) => p.name),
    ["direct", "transitive"]
  );
});
test("content identity changes on a replacement at the same version", (t) => {
  const f = fixture(t);
  const before = contentIdentity(f.material);
  writeFileSync(join(f.material, "LICENSE.txt"), "replacement");
  assert.notEqual(contentIdentity(f.material), before);
});
test("missing baseline runs full check; unchanged inventory skips it", (t) => {
  const f = fixture(t);
  const first = f.verify();
  assert.equal(first.full, true);
  assert.equal(f.verify({ baseline: first }).full, false);
  assert.equal(f.verify({ baseline: first, force: true }).full, true);
  assert.equal(
    f.verify({ baseline: { ...first, result: "failure" } }).full,
    true
  );
  assert.equal(
    f.verify({ baseline: first, verifier: "new-verifier" }).full,
    true
  );
});
test("version and content changes both trigger full checks", (t) => {
  const f = fixture(t);
  const baseline = f.verify();
  for (const property of ["id", "content", "source"]) {
    const inventory = structuredClone(baseline.inventory);
    inventory.components[0][property] += "changed";
    assert.equal(needsFullCheck(inventory, baseline, f.options.verifier), true);
  }
});
test("missing notices on unchanged inventory block publication and leave baseline intact", (t) => {
  const f = fixture(t);
  const baseline = f.verify();
  const saved = JSON.stringify(baseline);
  rmSync(join(f.material, "LICENSE.txt"));
  assert.throws(() => f.verify({ baseline }), /file manifest/);
  assert.equal(JSON.stringify(baseline), saved);
  // Rewriting the embedded manifest cannot bypass the retained verified manifest.
  f.refresh();
  assert.throws(() => f.verify({ baseline }), /changed without a full check/);
  assert.throws(() => f.verify({ baseline, force: true }), /Missing notice/);
});
test("missing source instructions are rejected in automatic and manual checks", (t) => {
  const f = fixture(t);
  const baseline = f.verify();
  rmSync(join(f.material, "SOURCE-INSTRUCTIONS.txt"));
  f.refresh();
  for (const force of [false, true])
    assert.throws(() => f.verify({ baseline, force }), /source instructions/);
});
test("MPL source must match the installed content, including modifications", (t) => {
  const f = fixture(t);
  writeFileSync(join(f.material, "sources/mpl/lib.rs"), "modified source");
  f.refresh();
  assert.throws(() => validateMaterials(f.material), /MPL source/);
  f.inventory.components[0].content = contentIdentity(
    join(f.material, "sources/mpl")
  );
  writeJson(join(f.material, "inventory.json"), f.inventory);
  f.refresh();
  assert.doesNotThrow(() => validateMaterials(f.material));
});
test("manual full check permits intentional notice changes on unchanged inventory", (t) => {
  const f = fixture(t);
  const baseline = f.verify();
  writeFileSync(
    join(f.material, "LICENSE.txt"),
    "Mozilla Public License Version 2.0 updated fixture notice"
  );
  f.refresh();
  assert.throws(() => f.verify({ baseline }), /full check/);
  assert.equal(f.verify({ baseline, force: true }).full, true);
  assert.equal(f.verify({ force: true }).full, true);
});
test("each final container must carry identical material", (t) => {
  const f = fixture(t);
  const different = structuredClone(f.verify());
  let count = 0;
  assert.throws(
    () =>
      f.verify({
        inspect: (_path, callback) => {
          if (count++) {
            writeFileSync(join(f.material, "LICENSE.txt"), "different notices");
            f.refresh();
          }
          return callback(f.app);
        },
      }),
    /different compliance material/
  );
  assert.equal(different.result, "pass");
});
test("a passing record is bound to exact assets before draft creation", (t) => {
  const f = fixture(t);
  writeJson(join(f.directory, "compliance.json"), f.verify());
  assert.doesNotThrow(() =>
    verifyRetainedCompliance(f.directory, f.state, f.options.inspect)
  );
  writeFileSync(join(f.directory, f.state.assets[0].name), "changed archive");
  assert.throws(
    () => verifyRetainedCompliance(f.directory, f.state, f.options.inspect),
    /checksum/
  );
});
test("records from other commits or packages cannot authorize upload", (t) => {
  const f = fixture(t);
  const record = f.verify();
  for (const change of [
    { commit: "b".repeat(40) },
    { tag: "v2" },
    { channel: "release" },
    { result: "fail" },
    { assets: [] },
  ]) {
    writeJson(join(f.directory, "compliance.json"), { ...record, ...change });
    assert.throws(
      () => verifyRetainedCompliance(f.directory, f.state, f.options.inspect),
      /does not identify/
    );
  }
});
test("real app tar inspection detects a removed notice on unchanged inventory", (t) => {
  const f = fixture(t);
  const archive = join(f.directory, "real.app.tar.gz");
  const packageArchive = () =>
    execFileSync("tar", ["-czf", archive, "-C", f.directory, "Xaga.app"]);
  packageArchive();
  const baseline = inspectAsset(archive, (app) =>
    validateMaterials(join(app, "Contents/Resources/resources/compliance"))
  );
  assert.deepEqual(baseline.inventory, f.inventory);
  rmSync(join(f.material, "LICENSE.txt"));
  packageArchive();
  assert.throws(
    () =>
      inspectAsset(archive, (app) =>
        validateMaterials(join(app, "Contents/Resources/resources/compliance"))
      ),
    /file manifest/
  );
});
function release(name, channel, time, record) {
  return {
    tag_name: name,
    draft: false,
    prerelease: channel === "rc",
    published_at: time,
    assets: [
      { name: "compliance.json" },
      ...record.assets.map((asset) => ({
        name: asset.name,
        digest: `sha256:${asset.sha256}`,
      })),
    ],
  };
}
test("baseline is most recently published passing release for target and channel, across branches", (t) => {
  const f = fixture(t);
  const record = f.verify();
  const records = {
    old: { ...record, tag: "old" },
    current: { ...record, tag: "current" },
    failed: { ...record, tag: "failed", result: "fail" },
    other: { ...record, tag: "other", target: "other-target" },
  };
  const releases = [
    release("old", "rc", "2026-01-01", record),
    release("current", "rc", "2026-02-01", record),
    release("failed", "rc", "2026-03-01", record),
    release("other", "rc", "2026-04-01", record),
    { ...release("draft", "rc", "2026-05-01", record), draft: true },
    release("final", "release", "2026-06-01", record),
  ];
  const run = (_command, args) =>
    JSON.stringify(args[0] === "api" ? [releases] : records[args[2]]);
  assert.equal(
    findBaseline("fixture/xaga", "rc", "aarch64-apple-darwin", run).tag,
    "current"
  );
  assert.equal(findBaseline("fixture/xaga", "rc", "missing-target", run), null);
});
test("baseline lookup fails on API errors and mismatched published assets", (t) => {
  const f = fixture(t);
  const record = f.verify();
  assert.throws(
    () =>
      findBaseline("fixture/xaga", "rc", "aarch64-apple-darwin", () => {
        throw new Error("API unavailable");
      }),
    /API unavailable/
  );
  const published = release(record.tag, "rc", "2026-01-01", record);
  published.assets[1].digest = "sha256:other";
  const run = (_cmd, args) =>
    JSON.stringify(args[0] === "api" ? [[published]] : record);
  assert.throws(
    () => findBaseline("fixture/xaga", "rc", "aarch64-apple-darwin", run),
    /does not match assets/
  );
});

test(
  "real disk image inspection rejects missing material",
  {
    skip:
      process.platform !== "darwin" || process.env.XAGA_TEST_DISK_IMAGE !== "1",
  },
  (t) => {
    const f = fixture(t);
    const image = join(f.directory, "real.dmg");
    const staging = join(f.directory, "image-source");
    mkdirSync(staging);
    execFileSync("cp", ["-R", f.app, join(staging, "Xaga.app")]);
    const create = () => {
      rmSync(image, { force: true });
      execFileSync("hdiutil", [
        "create",
        "-quiet",
        "-srcfolder",
        staging,
        "-format",
        "UDZO",
        image,
      ]);
    };
    create();
    const inspect = (app) =>
      validateMaterials(join(app, "Contents/Resources/resources/compliance"));
    assert.deepEqual(inspectAsset(image, inspect).inventory, f.inventory);
    rmSync(
      join(
        staging,
        "Xaga.app/Contents/Resources/resources/compliance/LICENSE.txt"
      )
    );
    create();
    assert.throws(() => inspectAsset(image, inspect), /file manifest/);
  }
);
