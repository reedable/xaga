// Inspect final distribution containers and bind their license record to asset hashes.
import { execFileSync } from "node:child_process";
import {
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import {
  contentIdentity,
  fileManifest,
  readJson,
  releaseTarget,
  selectLicense,
  sha256,
  writeJson,
} from "./license-materials.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const equal = (a, b) => JSON.stringify(a) === JSON.stringify(b);
function readMaterials(directory) {
  const inventory = readJson(join(directory, "inventory.json"));
  const manifest = readJson(join(directory, "manifest.json"));
  const actual = fileManifest(directory);
  const materialFiles = { ...actual };
  delete materialFiles["manifest.json"];
  if (!equal(materialFiles, manifest))
    throw new Error("Compliance material differs from its file manifest");
  if (
    inventory.schema !== 1 ||
    inventory.target !== releaseTarget ||
    !inventory.components?.length
  )
    throw new Error("Invalid dependency inventory");
  if (
    !actual["SOURCE-INSTRUCTIONS.txt"] ||
    !readFileSync(join(directory, "SOURCE-INSTRUCTIONS.txt"), "utf8").trim()
  )
    throw new Error("Missing source instructions");
  return { inventory, manifest: actual };
}
export function validateMaterials(directory) {
  const { inventory, manifest } = readMaterials(directory);
  const actual = manifest;
  const ids = new Set();
  for (const component of inventory.components) {
    if (
      ids.has(component.id) ||
      !/^[a-f0-9]{64}$/.test(component.content) ||
      !component.source ||
      !equal(selectLicense(component.license), component.selected)
    )
      throw new Error(`Invalid component identity or license: ${component.id}`);
    ids.add(component.id);
    if (
      !component.notices?.length ||
      component.notices.some(
        (path) => !actual[path] || !readFileSync(join(directory, path)).length
      )
    )
      throw new Error(`Missing notice: ${component.id}`);
    if (
      component.selected.includes("LicenseRef-Unknown") &&
      !component.notices.some((path) =>
        readFileSync(join(directory, path), "utf8").includes("Unknown")
      )
    )
      throw new Error(`Missing distribution disclosure: ${component.id}`);
    if (component.selected.includes("MPL-2.0")) {
      const source = component.sourceDirectory;
      if (
        !source ||
        !source.startsWith("sources/") ||
        source.includes("..") ||
        !existsSync(join(directory, source)) ||
        contentIdentity(join(directory, source)) !==
          (component.sourceContent || component.content)
      )
        throw new Error(`Missing or mismatched MPL source: ${component.id}`);
    }
  }
  return { inventory, manifest };
}
export function needsFullCheck(inventory, baseline, verifier) {
  return (
    !baseline ||
    baseline.schema !== 1 ||
    baseline.result !== "pass" ||
    baseline.verifier !== verifier ||
    !equal(inventory, baseline.inventory)
  );
}
export function verifyAssetHashes(directory, assets) {
  if (
    !Array.isArray(assets) ||
    assets.length !== 2 ||
    new Set(assets.map((asset) => asset.name)).size !== 2 ||
    !assets.some((asset) => asset.name.endsWith(".app.tar.gz")) ||
    !assets.some((asset) => asset.name.endsWith(".dmg"))
  )
    throw new Error("Expected app archive and disk image");
  for (const asset of assets) {
    if (
      !/^[A-Za-z0-9_.-]+$/.test(asset.name) ||
      sha256(readFileSync(join(directory, asset.name))) !== asset.sha256
    )
      throw new Error(`Artifact checksum mismatch: ${asset.name}`);
  }
}
function command(name, args, options = {}) {
  return execFileSync(name, args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    ...options,
  }).trim();
}
export function inspectAsset(path, inspect) {
  const temporary = mkdtempSync(join(tmpdir(), "xaga-compliance-"));
  let mounted = false;
  try {
    if (path.endsWith(".app.tar.gz")) {
      const entries = command("tar", ["-tzf", path]).split("\n");
      if (
        entries.some(
          (entry) =>
            !entry.startsWith("Xaga.app/") || entry.split("/").includes("..")
        )
      )
        throw new Error("Unexpected archive member");
      command("tar", ["-xzf", path, "-C", temporary]);
      return inspect(join(temporary, "Xaga.app"));
    }
    if (!path.endsWith(".dmg"))
      throw new Error("Unsupported release container");
    const mount = join(temporary, "mount");
    mkdirSync(mount);
    command("hdiutil", [
      "attach",
      "-readonly",
      "-nobrowse",
      "-mountpoint",
      mount,
      path,
    ]);
    mounted = true;
    try {
      return inspect(join(mount, "Xaga.app"));
    } finally {
      command("hdiutil", ["detach", mount]);
      mounted = false;
    }
  } finally {
    // Preserve a failed-to-detach mount for recovery rather than recursing into it.
    if (!mounted) rmSync(temporary, { recursive: true, force: true });
  }
}
// Read-only lookup: draft, failed, and unpublished records never become baselines.
export function findBaseline(repository, channel, target, run = command) {
  if (!/^[\w.-]+\/[\w.-]+$/.test(repository || ""))
    throw new Error("GITHUB_REPOSITORY is required for baseline lookup");
  const releases = JSON.parse(
    run("gh", [
      "api",
      "--paginate",
      "--slurp",
      `repos/${repository}/releases?per_page=100`,
    ])
  )
    .flat()
    .filter(
      (release) =>
        !release.draft &&
        release.published_at &&
        release.prerelease === (channel === "rc")
    )
    .sort((a, b) => b.published_at.localeCompare(a.published_at));
  for (const release of releases) {
    if (!release.assets?.some((asset) => asset.name === "compliance.json"))
      continue;
    const record = JSON.parse(
      run("gh", [
        "release",
        "download",
        release.tag_name,
        "--repo",
        repository,
        "--pattern",
        "compliance.json",
        "--output",
        "-",
      ])
    );
    if (
      record.schema !== 1 ||
      record.result !== "pass" ||
      record.target !== target ||
      record.channel !== channel ||
      record.tag !== release.tag_name
    )
      continue;
    // The verification record and published release must identify the same complete assets.
    if (
      !Array.isArray(record.assets) ||
      record.assets.length !== 2 ||
      record.assets.some(
        (asset) =>
          !release.assets.some(
            (published) =>
              published.name === asset.name &&
              published.digest === `sha256:${asset.sha256}`
          )
      )
    )
      throw new Error(
        `Published compliance record does not match assets: ${release.tag_name}`
      );
    return record;
  }
  return null;
}
export function verifyPackages(
  directory,
  state,
  {
    baseline = null,
    force = false,
    inspect = inspectAsset,
    verifier = verifierIdentity(),
    expected = null,
  } = {}
) {
  verifyAssetHashes(directory, state.assets);
  let materials;
  for (const asset of state.assets) {
    const value = inspect(join(directory, asset.name), (app) => {
      if (!lstatSync(join(app, "Contents/MacOS/Xaga")).isFile())
        throw new Error("Missing application binary");
      const directory = join(app, "Contents/Resources/resources/compliance");
      const material = readMaterials(directory);
      return force || needsFullCheck(material.inventory, baseline, verifier)
        ? validateMaterials(directory)
        : material;
    });
    if (materials && !equal(materials, value))
      throw new Error(
        "App archive and disk image have different compliance material"
      );
    materials = value;
  }
  const full = force || needsFullCheck(materials.inventory, baseline, verifier);
  if (!full && !equal(materials.manifest, baseline.manifest))
    throw new Error(
      "Compliance files changed without a full check; run the manual check before publication"
    );
  if (expected && !equal(materials, expected))
    throw new Error("Packaged compliance files differ from generated material");
  return {
    schema: 1,
    result: "pass",
    target: materials.inventory.target,
    channel: state.mode,
    tag: state.tag,
    commit: state.commit,
    assets: state.assets,
    verifier,
    full,
    baseline: baseline?.tag || null,
    ...materials,
  };
}
export function verifierIdentity() {
  return sha256(
    ["license-materials.mjs", "release-compliance.mjs"]
      .map((name) => readFileSync(join(root, "scripts", name), "utf8"))
      .join("\n")
  );
}
export function verifyRetainedCompliance(
  directory,
  state,
  inspect = inspectAsset
) {
  const record = readJson(join(directory, "compliance.json"));
  if (
    record.schema !== 1 ||
    record.result !== "pass" ||
    record.tag !== state.tag ||
    record.channel !== state.mode ||
    record.commit !== state.commit ||
    record.target !== releaseTarget ||
    !equal(record.assets, state.assets)
  )
    throw new Error("Compliance check does not identify these release assets");
  const result = verifyPackages(directory, state, {
    baseline: record,
    verifier: record.verifier,
    inspect,
  });
  if (
    !equal(result.inventory, record.inventory) ||
    !equal(result.manifest, record.manifest)
  )
    throw new Error(
      "Packaged material differs from the verified compliance record"
    );
  return record;
}
if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  try {
    const directory = resolve(process.env.RELEASE_PACKAGE || "");
    if (!process.env.RELEASE_PACKAGE)
      throw new Error("RELEASE_PACKAGE is required");
    const state = readJson(join(directory, "release.json"));
    const force = process.argv.includes("--full");
    const baseline = force
      ? null
      : findBaseline(process.env.GITHUB_REPOSITORY, state.mode, releaseTarget);
    const record = verifyPackages(directory, state, { baseline, force });
    writeJson(join(directory, "compliance.json"), record);
    console.log(
      `Compliance passed for ${state.tag}; full check: ${record.full}`
    );
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
