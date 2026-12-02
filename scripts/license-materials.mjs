// Generate distribution material from the installed, locked build inputs.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  lstatSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const releaseTarget = "aarch64-apple-darwin";
export const materialDirectory = "src-tauri/resources/compliance";
export const sha256 = (bytes) =>
  createHash("sha256").update(bytes).digest("hex");
export const readJson = (path) => JSON.parse(readFileSync(path, "utf8"));
export function writeJson(path, value) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, JSON.stringify(value, null, 2) + "\n");
}
export function files(directory, prefix = "") {
  return readdirSync(directory)
    .sort()
    .flatMap((name) => {
      if ([".git", "node_modules", "target", ".cargo-ok"].includes(name))
        return [];
      const path = join(directory, name);
      const stat = lstatSync(path);
      if (stat.isSymbolicLink())
        throw new Error(`Unresolved symbolic link: ${path}`);
      return stat.isDirectory()
        ? files(path, prefix + name + "/")
        : [prefix + name];
    });
}
export function fileManifest(directory) {
  return Object.fromEntries(
    files(directory).map((path) => [
      path,
      sha256(readFileSync(join(directory, path))),
    ])
  );
}
export const contentIdentity = (directory) =>
  sha256(JSON.stringify(fileManifest(directory)));
const noticeName =
  /^(licen[sc]es?|copying|copyright|notices?|authors|attributions?|patents?|third[-_]?party[-_]?notices)([._-]|$)/i;

// Unknown terms fail closed. OR selects one supported alternative; AND retains all obligations.
const supported = new Set([
  "MIT",
  "LicenseRef-Reedable-Proprietary",
  "LicenseRef-Unknown",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "ISC",
  "Zlib",
  "BSL-1.0",
  "MPL-2.0",
  "Unicode-3.0",
  "CC0-1.0",
  "0BSD",
  "MIT-0",
  "Unlicense",
  "CDLA-Permissive-2.0",
  "CC-BY-SA-3.0",
  "LicenseRef-Reedable-Lliwio-All-Rights-Reserved",
]);
export function selectLicense(expression) {
  if (typeof expression !== "string" || !expression.trim())
    throw new Error("Missing license declaration");
  const tokens = expression.replaceAll("/", " OR ").match(/\(|\)|[^\s()]+/g);
  let index = 0;
  function atom() {
    if (tokens[index] === "(") {
      index++;
      const value = or();
      if (tokens[index++] !== ")")
        throw new Error("Unbalanced license expression");
      return value;
    }
    const token = tokens[index++];
    if (!token || ["OR", "AND", ")", "WITH"].includes(token))
      throw new Error("Invalid license expression");
    if (tokens[index] === "WITH") {
      index += 2;
      return null; // Exceptions require a reviewed alternative or an explicit policy change.
    }
    return supported.has(token) ? [token] : null;
  }
  function and() {
    let value = atom();
    while (tokens[index] === "AND") {
      index++;
      const next = atom();
      value = value && next ? [...value, ...next] : null;
    }
    return value;
  }
  function or() {
    let value = and();
    while (tokens[index] === "OR") {
      index++;
      const next = and();
      // Prefer Apache's standard binary-distribution terms when offered.
      // Otherwise retain the first supported alternative.
      if (
        !value ||
        (next?.includes("Apache-2.0") && !value.includes("Apache-2.0"))
      )
        value = next;
    }
    return value;
  }
  const selected = or();
  if (index !== tokens.length || !selected)
    throw new Error(`Unresolved license: ${expression}`);
  return [...new Set(selected)];
}
function run(root, command, args) {
  return execFileSync(command, args, {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  }).trim();
}

// Includes the normal-dependency closure of the app, conservatively retaining proc-macro inputs.
export function rustInputs(metadata) {
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const seen = new Set();
  function visit(id) {
    if (seen.has(id)) return;
    seen.add(id);
    for (const dep of nodes.get(id).deps)
      if (dep.dep_kinds.some((kind) => kind.kind === null)) visit(dep.pkg);
  }
  const app = metadata.packages.find(
    (pkg) => pkg.name === "xaga" && metadata.workspace_members.includes(pkg.id)
  );
  if (!app) throw new Error("Missing Xaga package in Cargo metadata");
  visit(app.id);
  return metadata.packages.filter(
    (pkg) => seen.has(pkg.id) && !metadata.workspace_members.includes(pkg.id)
  );
}
export function generateMaterials(root, target = releaseTarget, execute = run) {
  if (target !== releaseTarget)
    throw new Error(`Unreviewed distribution target: ${target}`);
  const metadata = JSON.parse(
    execute(root, "cargo", [
      "metadata",
      "--locked",
      "--offline",
      "--format-version",
      "1",
      "--filter-platform",
      target,
    ])
  );
  const lock = readJson(join(root, "package-lock.json"));
  const frontend = readJson(join(root, "target/compliance/frontend.json"));
  const supplements = readJson(join(root, "compliance/supplements.json"));
  const output = join(root, materialDirectory);
  rmSync(output, { recursive: true, force: true });
  mkdirSync(output, { recursive: true });
  writeFileSync(join(output, ".gitkeep"), "");
  const components = [];
  const errors = [];
  function add(
    kind,
    name,
    version,
    source,
    directory,
    license,
    extraNotices = [],
    coveredSource = null
  ) {
    const id = `${kind}:${name}@${version}`;
    try {
      const content = contentIdentity(directory);
      const supplement = supplements.components.find((item) => item.id === id);
      if (supplement && supplement.content !== content)
        throw new Error("Supplement does not match installed content");
      license ||= supplement?.license;
      const selected = selectLicense(license);
      if (
        selected.includes("LicenseRef-Reedable-Lliwio-All-Rights-Reserved") &&
        (kind !== "npm" ||
          name !== "@reedable/lliwio-css" ||
          supplement?.distributionPermission !== "copyright-owner")
      )
        throw new Error(
          "Proprietary lliwio distribution requires explicit copyright-owner authorization and a content-pinned supplement"
        );
      for (const identifier of selected) {
        if (["MPL-2.0", "Apache-2.0"].includes(identifier))
          extraNotices.push(
            join(root, "compliance/licenses", `${identifier}.txt`)
          );
      }
      const slug = sha256(id).slice(0, 20);
      const notices = files(directory).filter(
        (path) =>
          noticeName.test(basename(directory)) ||
          path.split("/").some((part) => noticeName.test(part))
      );
      if (supplement)
        extraNotices.push(
          ...supplement.notices.map((path) => join(root, path))
        );
      if (notices.length + extraNotices.length === 0)
        throw new Error("No license text or reviewed supplement");
      const distributed = [];
      for (const path of notices) {
        const destination = `notices/${slug}/${path}`;
        mkdirSync(dirname(join(output, destination)), { recursive: true });
        copyFileSync(join(directory, path), join(output, destination));
        distributed.push(destination);
      }
      extraNotices.forEach((path, index) => {
        const destination = `notices/${slug}/supplement-${index}.txt`;
        mkdirSync(dirname(join(output, destination)), { recursive: true });
        copyFileSync(path, join(output, destination));
        distributed.push(destination);
      });
      let sourceDirectory = null;
      let sourceContent = null;
      if (selected.includes("MPL-2.0")) {
        if (kind === "native" && !coveredSource)
          throw new Error(
            "Native MPL-covered component requires matching source, not only its binary archive"
          );
        const sourceRoot = coveredSource || directory;
        sourceContent = contentIdentity(sourceRoot);
        sourceDirectory = `sources/${slug}`;
        // Offer the exact installed files, including local modifications, without relying on a live URL.
        for (const path of files(sourceRoot)) {
          mkdirSync(dirname(join(output, sourceDirectory, path)), {
            recursive: true,
          });
          copyFileSync(
            join(sourceRoot, path),
            join(output, sourceDirectory, path)
          );
        }
      }
      components.push({
        id,
        license,
        selected,
        source,
        content,
        notices: distributed.sort(),
        sourceDirectory,
        sourceContent,
      });
    } catch (error) {
      errors.push(`${id}: ${error.message}`);
    }
  }
  for (const pkg of rustInputs(metadata))
    add(
      "cargo",
      pkg.name,
      pkg.version,
      pkg.source || "local-path",
      dirname(pkg.manifest_path),
      pkg.license
    );
  for (const path of [...new Set(frontend.packages)].sort()) {
    if (!path.startsWith("node_modules/") || path.includes(".."))
      throw new Error("Invalid frontend package path");
    const pkg = readJson(join(root, path, "package.json"));
    const resolved = lock.packages[path];
    if (!resolved || pkg.version !== resolved.version)
      throw new Error(`Frontend lock mismatch: ${path}`);
    add(
      "npm",
      pkg.name,
      pkg.version,
      { resolved: resolved.resolved, integrity: resolved.integrity },
      join(root, path),
      pkg.license
    );
  }
  // These resources are shipped outside either package graph. Hash the entire resource tree.
  add(
    "resource",
    "EasyPrivacy",
    "snapshot",
    "https://easylist.to/",
    join(root, "src-tauri/resources/easyprivacy"),
    "CC-BY-SA-3.0"
  );
  // Include fixture attribution conservatively; production builds normally exclude the test-only fixture.
  add(
    "resource",
    "AVIF-test-fixture",
    "1",
    "https://github.com/link-u/avif-sample-images",
    join(root, "src-tauri/tests/fixtures"),
    "BSD-2-Clause",
    [join(root, "src-tauri/tests/fixtures/README.md")]
  );
  const sysroot = execute(root, "rustc", ["--print", "sysroot"]);
  const libraries = join(sysroot, "lib/rustlib", target, "lib");
  const toolchainSource = {
    reference: "https://www.rust-lang.org/",
    libraries: Object.fromEntries(
      readdirSync(libraries)
        .filter((name) => name.endsWith(".rlib"))
        .sort()
        .map((name) => [name, sha256(readFileSync(join(libraries, name)))])
    ),
  };
  if (!Object.keys(toolchainSource.libraries).length)
    errors.push("Missing Rust standard-library archives");
  add(
    "toolchain",
    "Rust-standard-library",
    execute(root, "rustc", ["--version"]),
    toolchainSource,
    join(sysroot, "share/doc/rust/licenses"),
    "MIT OR Apache-2.0",
    [join(sysroot, "share/doc/rust/COPYRIGHT-library.html")]
  );
  // Native archives downloaded by build scripts need explicit source, content, and notice records.
  for (const native of supplements.native) {
    const path = resolve(
      root,
      native.directory.replaceAll("${HOME}", process.env.HOME)
    );
    if (!existsSync(path)) {
      errors.push(`${native.id}: missing native distribution ${path}`);
      continue;
    }
    if (contentIdentity(path) !== native.content) {
      errors.push(
        `${native.id}: native archive content differs from the reviewed distribution`
      );
      continue;
    }
    const coveredSource = native.coveredSourceDirectory
      ? resolve(
          root,
          native.coveredSourceDirectory.replaceAll("${HOME}", process.env.HOME)
        )
      : null;
    if (
      coveredSource &&
      contentIdentity(coveredSource) !== native.sourceContent
    ) {
      errors.push(
        `${native.id}: matching source differs from the reviewed source identity`
      );
      continue;
    }
    add(
      "native",
      native.id,
      native.version,
      native.source,
      path,
      native.license,
      native.notices.map((name) => join(root, name)),
      coveredSource
    );
  }
  if (!supplements.native.some((item) => item.id === "onnxruntime"))
    errors.push(
      "ONNX Runtime native distribution has no reviewed notice record"
    );
  if (errors.length) {
    rmSync(output, { recursive: true, force: true });
    mkdirSync(output, { recursive: true });
    writeFileSync(join(output, ".gitkeep"), "");
    writeJson(join(root, "target/compliance/unresolved.json"), {
      target,
      errors,
    });
    throw new Error("Unresolved distribution material:\n" + errors.join("\n"));
  }
  rmSync(join(root, "target/compliance/unresolved.json"), { force: true });
  components.sort((a, b) => a.id.localeCompare(b.id, "en"));
  const inventory = { schema: 1, target, components };
  writeJson(join(output, "inventory.json"), inventory);
  writeFileSync(
    join(output, "SOURCE-INSTRUCTIONS.txt"),
    "Third-party licenses and source\n\nSee inventory.json for every included component, selected license, immutable content identity, and notice file. The inventory conservatively includes normal Rust dependencies (including code generation inputs), emitted frontend packages, and bundled resources.\n\nMPL-2.0 source is supplied beside these instructions in sources/. Each sourceDirectory in inventory.json identifies the exact installed source used for that component, including any modifications. You may use, modify, and distribute those files under MPL-2.0; the license and source notices remain applicable. These rights are not restricted by the Xaga license. No request, payment, or network access is needed to obtain the supplied source.\n\nAll other selected licenses and preserved upstream notices are in notices/. Unknown identifies missing publisher licensing and binary source provenance. Its DISTRIBUTION notice preserves available upstream terms and source references and explains the limits of their verified correspondence to the binary. It conveys no additional rights.\n"
  );
  writeJson(join(output, "manifest.json"), fileManifest(output));
  return inventory;
}
if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  try {
    generateMaterials(resolve(dirname(fileURLToPath(import.meta.url)), ".."));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
