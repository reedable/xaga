import assert from "node:assert/strict";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import {
  contentIdentity,
  fileManifest,
  generateMaterials,
  materialDirectory,
  readJson,
  writeJson,
} from "./license-materials.mjs";
import { validateMaterials } from "./release-compliance.mjs";

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), "xaga-material-test-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const write = (path, text) => {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
  };
  for (const path of [
    "crate",
    "node_modules/frontend",
    "src-tauri/resources/easyprivacy",
    "sysroot/share/doc/rust/licenses",
    "native",
  ])
    write(`${path}/LICENSE`, "MIT License fixture distribution terms");
  write("crate/lib.rs", "// MPL covered fixture source\n");
  write("crate/LICENSE", "Mozilla Public License Version 2.0");
  write("crate/vendor/PATENTS", "Fixture patent distribution terms");
  write("compliance/licenses/Apache-2.0.txt", "Apache License Version 2.0");
  write(
    "compliance/licenses/MPL-2.0.txt",
    "Mozilla Public License Version 2.0"
  );
  write(
    "src-tauri/tests/fixtures/README.md",
    "BSD-2-Clause fixture attribution"
  );
  write("src-tauri/tests/fixtures/image.avif", "fixture bytes");
  write(
    "sysroot/share/doc/rust/COPYRIGHT-library.html",
    "Toolchain attributions"
  );
  write(
    "sysroot/lib/rustlib/aarch64-apple-darwin/lib/libstd.rlib",
    "fixture standard library"
  );
  write("native/libonnxruntime.a", "fixture native code");
  writeJson(join(root, "node_modules/frontend/package.json"), {
    name: "frontend",
    version: "1",
    license: "MIT",
  });
  writeJson(join(root, "package-lock.json"), {
    packages: {
      "node_modules/frontend": {
        version: "1",
        resolved: "https://example.test/frontend-1.tgz",
        integrity: "fixture-integrity",
      },
    },
  });
  writeJson(join(root, "target/compliance/frontend.json"), {
    packages: ["node_modules/frontend"],
  });
  const supplements = {
    components: [],
    native: [
      {
        id: "onnxruntime",
        version: "1",
        directory: "native",
        content: contentIdentity(join(root, "native")),
        source: "https://example.test/native-v1.tgz#sha256=fixture",
        license: "MIT",
        notices: [],
      },
    ],
  };
  writeJson(join(root, "compliance/supplements.json"), supplements);
  const metadata = {
    workspace_members: ["xaga"],
    packages: [
      { id: "xaga", name: "xaga" },
      {
        id: "crate",
        name: "fixture",
        version: "1",
        source: "registry+fixture",
        license: "MPL-2.0",
        manifest_path: join(root, "crate/Cargo.toml"),
      },
    ],
    resolve: {
      nodes: [
        { id: "xaga", deps: [{ pkg: "crate", dep_kinds: [{ kind: null }] }] },
        { id: "crate", deps: [] },
      ],
    },
  };
  const run = (_root, command, args) =>
    command === "cargo"
      ? JSON.stringify(metadata)
      : args[0] === "--print"
        ? join(root, "sysroot")
        : "rustc fixture";
  const generate = () => generateMaterials(root, "aarch64-apple-darwin", run);
  return {
    root,
    write,
    generate,
    metadata,
    supplements,
    output: join(root, materialDirectory),
  };
}
test("generation preserves notices, selected licenses, exact MPL source, and supplemental components", (t) => {
  const f = fixture(t);
  const inventory = f.generate();
  assert.ok(
    inventory.components.some((component) => component.id === "npm:frontend@1")
  );
  assert.ok(
    inventory.components.some(
      (component) => component.id === "native:onnxruntime@1"
    )
  );
  const mpl = inventory.components.find(
    (component) => component.id === "cargo:fixture@1"
  );
  assert.equal(
    readFileSync(join(f.output, mpl.sourceDirectory, "lib.rs"), "utf8"),
    readFileSync(join(f.root, "crate/lib.rs"), "utf8")
  );
  assert.ok(mpl.notices.length);
  const patent = mpl.notices.find((path) => path.endsWith("/vendor/PATENTS"));
  assert.ok(patent);
  assert.equal(
    readFileSync(join(f.output, patent), "utf8"),
    "Fixture patent distribution terms"
  );
  assert.deepEqual(validateMaterials(f.output).inventory, inventory);
  const before = fileManifest(f.output);
  f.generate();
  assert.deepEqual(fileManifest(f.output), before);
});
test("same-version replacement changes identity and packages the modified MPL source", (t) => {
  const f = fixture(t);
  const first = f
    .generate()
    .components.find((component) => component.id === "cargo:fixture@1");
  f.write("crate/lib.rs", "// modified MPL source\n");
  const next = f
    .generate()
    .components.find((component) => component.id === first.id);
  assert.notEqual(next.content, first.content);
  assert.equal(
    readFileSync(join(f.output, next.sourceDirectory, "lib.rs"), "utf8"),
    "// modified MPL source\n"
  );
});
test("unresolved licenses, absent notices, and changed native inputs fail and remove stale output", (t) => {
  const f = fixture(t);
  f.generate();
  f.metadata.packages[1].license = "Unknown";
  rmSync(join(f.root, "node_modules/frontend/LICENSE"));
  f.write("native/libonnxruntime.a", "replaced native archive");
  assert.throws(
    f.generate,
    (error) =>
      /Unresolved license/.test(error.message) &&
      /No license text/.test(error.message) &&
      /native archive content differs/.test(error.message)
  );
  assert.equal(existsSync(join(f.output, "manifest.json")), false);
  assert.deepEqual(Object.keys(fileManifest(f.output)), [".gitkeep"]);
});
test("reviewed supplements are pinned to the entire installed source content", (t) => {
  const f = fixture(t);
  rmSync(join(f.root, "crate/LICENSE"));
  f.write("compliance/LICENSE-fixture", "Mozilla Public License Version 2.0");
  f.supplements.components.push({
    id: "cargo:fixture@1",
    content: contentIdentity(join(f.root, "crate")),
    notices: ["compliance/LICENSE-fixture"],
  });
  writeJson(join(f.root, "compliance/supplements.json"), f.supplements);
  assert.doesNotThrow(f.generate);
  f.write("crate/lib.rs", "replacement");
  assert.throws(f.generate, /Supplement does not match/);
});
test("version mismatch against frontend lock is rejected", (t) => {
  const f = fixture(t);
  const pkg = readJson(join(f.root, "node_modules/frontend/package.json"));
  pkg.version = "2";
  writeJson(join(f.root, "node_modules/frontend/package.json"), pkg);
  assert.throws(f.generate, /Frontend lock mismatch/);
});

test("native MPL components require matching source distinct from the binary input", (t) => {
  const f = fixture(t);
  const native = f.supplements.native[0];
  native.license = "MPL-2.0";
  writeJson(join(f.root, "compliance/supplements.json"), f.supplements);
  assert.throws(f.generate, /requires matching source/);
  f.write("native-source/lib.cpp", "// original MPL source\n");
  native.coveredSourceDirectory = "native-source";
  native.sourceContent = contentIdentity(join(f.root, "native-source"));
  writeJson(join(f.root, "compliance/supplements.json"), f.supplements);
  const record = f
    .generate()
    .components.find((component) => component.id === "native:onnxruntime@1");
  assert.notEqual(record.content, record.sourceContent);
  assert.equal(
    readFileSync(join(f.output, record.sourceDirectory, "lib.cpp"), "utf8"),
    "// original MPL source\n"
  );
  assert.doesNotThrow(() => validateMaterials(f.output));
  f.write("native-source/lib.cpp", "// unreviewed change\n");
  assert.throws(f.generate, /source differs/);
});

test("standard library replacements at the same compiler version change the inventory", (t) => {
  const f = fixture(t);
  const first = f
    .generate()
    .components.find((component) => component.id.startsWith("toolchain:"));
  f.write(
    "sysroot/lib/rustlib/aarch64-apple-darwin/lib/libstd.rlib",
    "replacement stdlib"
  );
  const next = f
    .generate()
    .components.find((component) => component.id === first.id);
  assert.notDeepEqual(next.source, first.source);
});

test("owned proprietary lliwio can ship only with explicit, content-pinned permission", (t) => {
  const f = fixture(t);
  writeJson(join(f.root, "node_modules/frontend/package.json"), {
    name: "@reedable/lliwio-css",
    version: "0.0.5",
  });
  writeJson(join(f.root, "package-lock.json"), {
    packages: {
      "node_modules/frontend": {
        version: "0.0.5",
        resolved: "https://example.test/lliwio.tgz",
        integrity: "fixture",
      },
    },
  });
  f.write(
    "compliance/lliwio-notice.txt",
    "Copyright Reedable. All rights reserved. Included in Xaga with copyright-owner permission."
  );
  const supplement = {
    id: "npm:@reedable/lliwio-css@0.0.5",
    content: contentIdentity(join(f.root, "node_modules/frontend")),
    license: "LicenseRef-Reedable-Lliwio-All-Rights-Reserved",
    distributionPermission: "copyright-owner",
    notices: ["compliance/lliwio-notice.txt"],
  };
  f.supplements.components.push(supplement);
  writeJson(join(f.root, "compliance/supplements.json"), f.supplements);
  assert.ok(
    f
      .generate()
      .components.some(
        (component) =>
          component.id === supplement.id &&
          component.selected.includes(supplement.license)
      )
  );
  assert.doesNotThrow(() => validateMaterials(f.output));
  delete supplement.distributionPermission;
  writeJson(join(f.root, "compliance/supplements.json"), f.supplements);
  assert.throws(f.generate, /copyright-owner authorization/);
  supplement.distributionPermission = "copyright-owner";
  writeJson(join(f.root, "compliance/supplements.json"), f.supplements);
  const notice = join(f.root, "compliance/lliwio-notice.txt");
  rmSync(notice);
  assert.throws(f.generate, /lliwio-notice/);
  f.write(
    "compliance/lliwio-notice.txt",
    "Copyright Reedable. All rights reserved."
  );
  f.write("node_modules/frontend/changed.css", "body {}");
  assert.throws(f.generate, /Supplement does not match/);
});

test("proprietary permission cannot authorize another package or replace a pinned supplement", (t) => {
  const f = fixture(t);
  const license = "LicenseRef-Reedable-Lliwio-All-Rights-Reserved";
  const directory = join(f.root, "node_modules/frontend");
  writeJson(join(directory, "package.json"), {
    name: "frontend",
    version: "1",
    license,
  });
  f.supplements.components.push({
    id: "npm:frontend@1",
    content: contentIdentity(directory),
    distributionPermission: "copyright-owner",
    notices: [],
  });
  writeJson(join(f.root, "compliance/supplements.json"), f.supplements);
  assert.throws(f.generate, /copyright-owner authorization/);

  writeJson(join(directory, "package.json"), {
    name: "@reedable/lliwio-css",
    version: "1",
    license,
  });
  assert.throws(f.generate, /copyright-owner authorization/);
});

test("owner-authorized proprietary material is preserved and content pinned", (t) => {
  const f = fixture(t);
  f.write(
    "node_modules/frontend/package.json",
    JSON.stringify({ name: "frontend", version: "1" })
  );
  rmSync(join(f.root, "node_modules/frontend/LICENSE"));
  f.write(
    "compliance/owner-notice.txt",
    "Copyright Reedable. Proprietary. Bundling authorized by owner."
  );
  f.supplements.components.push({
    id: "npm:frontend@1",
    content: contentIdentity(join(f.root, "node_modules/frontend")),
    license: "LicenseRef-Reedable-Proprietary",
    notices: ["compliance/owner-notice.txt"],
  });
  writeJson(join(f.root, "compliance/supplements.json"), f.supplements);
  const inventory = f.generate();
  const component = inventory.components.find(
    (item) => item.id === "npm:frontend@1"
  );
  assert.deepEqual(component.selected, ["LicenseRef-Reedable-Proprietary"]);
  assert.equal(
    readFileSync(join(f.output, component.notices[0]), "utf8"),
    readFileSync(join(f.root, "compliance/owner-notice.txt"), "utf8")
  );
  assert.deepEqual(validateMaterials(f.output).inventory, inventory);
  f.write("node_modules/frontend/changed.css", "body {}");
  assert.throws(f.generate, /Supplement does not match installed content/);
});

test("unspecified native distribution terms require a packaged disclosure", (t) => {
  const f = fixture(t);
  const label = "LicenseRef-Unknown";
  f.supplements.native[0].license = label;
  f.write(
    "compliance/disclosure.txt",
    `${label}\nPublisher terms and binary source correspondence are unspecified.`
  );
  f.supplements.native[0].notices.push("compliance/disclosure.txt");
  writeJson(join(f.root, "compliance/supplements.json"), f.supplements);
  const inventory = f.generate();
  validateMaterials(f.output);
  const native = inventory.components.find(
    (item) => item.id === "native:onnxruntime@1"
  );
  const disclosure = native.notices.find((path) =>
    readFileSync(join(f.output, path), "utf8").includes(label)
  );
  writeFileSync(join(f.output, disclosure), "Generic upstream license only");
  const manifest = fileManifest(f.output);
  delete manifest["manifest.json"];
  writeJson(join(f.output, "manifest.json"), manifest);
  assert.throws(
    () => validateMaterials(f.output),
    /Missing distribution disclosure/
  );
});
