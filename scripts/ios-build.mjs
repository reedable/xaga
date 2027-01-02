// Shared by the commands that build the iOS app for a simulator or an iPad.

import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { resolve } from "node:path";
import { ROOT } from "./alpha-icons.mjs";

// The pinned ort-sys release has no iOS library. These are the static ONNX Runtime
// libraries that ort-sys 2.0.0-rc.15 publishes, with the checksums from its
// build/download/dist.tsv.
export const onnxRuntimes = {
  aarch64: {
    url: "https://cdn.pyke.io/0/pyke:ort-rs/ms@1.31.0/aarch64-apple-ios+coreml.tar.lzma2",
    sha256: "fa5242714c3d26d06ba8f2b92a4d75943dd580f8c78a1f0252498155a1630d31",
  },
  "aarch64-sim": {
    url: "https://cdn.pyke.io/0/pyke:ort-rs/ms@1.31.0/aarch64-apple-ios-sim+coreml.tar.lzma2",
    sha256: "b16714ab5dd8e39e09677b14d4badcb90388e12d036349cd813f885cabfb8736",
  },
};

// The archive is a tar file in a raw LZMA2 stream, which neither Node nor tar reads.
const UNPACK = `
import io, lzma, sys, tarfile
source, output = sys.argv[1:]
filters = [{"id": lzma.FILTER_LZMA2, "dict_size": 1 << 26}]
with open(source, "rb") as file:
    data = lzma.decompress(file.read(), lzma.FORMAT_RAW, filters=filters)
with tarfile.open(fileobj=io.BytesIO(data)) as archive:
    member = next(m for m in archive if m.isfile() and m.name.split("/")[-1] == "libonnxruntime.a")
    with open(output, "wb") as file:
        file.write(archive.extractfile(member).read())
`;

export function verifyChecksum(data, expected) {
  const actual = createHash("sha256").update(data).digest("hex");
  if (actual !== expected) {
    throw new Error(
      `ONNX Runtime checksum mismatch: expected ${expected}, got ${actual}.`
    );
  }
}

async function onnxRuntimeDirectory({ url, sha256 }) {
  const directory = resolve(ROOT, "target/ios-onnxruntime", sha256);
  const library = resolve(directory, "libonnxruntime.a");
  if (existsSync(library)) return directory;

  console.log("Downloading ONNX Runtime for iOS");
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`ONNX Runtime download failed: HTTP ${response.status}.`);
  }
  const data = Buffer.from(await response.arrayBuffer());
  verifyChecksum(data, sha256);

  mkdirSync(directory, { recursive: true });
  const archive = resolve(directory, "archive.tar.lzma2");
  const partial = resolve(directory, "partial.a");
  writeFileSync(archive, data);
  execFileSync("/usr/bin/python3", ["-I", "-c", UNPACK, archive, partial], {
    stdio: "inherit",
  });
  renameSync(partial, library);
  rmSync(archive);
  return directory;
}

// In a release build, Xcode 27 hides the Swift functions that these packages call
// from Rust, and the app does not link (tauri-apps/tauri#16130). Debug information
// makes swift-rs build their Swift code in its debug configuration, which does not
// hide them. The Rust code stays optimized. Remove this once Tauri and the plugins
// are upgraded to versions that declare those functions public.
const swiftPackages = [
  "tauri",
  "tauri-plugin-dialog",
  "tauri-plugin-log",
  "tauri-plugin-opener",
];

export function tauriIosBuildArgs(target, options, onnxRuntimePath) {
  return [
    "run",
    "tauri",
    "--",
    "ios",
    "build",
    "--target",
    target,
    "--ci",
    ...options,
    "--",
    "--config",
    `env.ORT_LIB_LOCATION=${JSON.stringify(onnxRuntimePath)}`,
    ...swiftPackages.flatMap((name) => [
      "--config",
      `profile.release.package.${name}.debug="line-tables-only"`,
    ]),
  ];
}

export function requireXcodeProject() {
  if (!existsSync(resolve(ROOT, "src-tauri/gen/apple/project.yml"))) {
    throw new Error(
      "The Xcode project is missing. Run `npm run tauri -- ios init` first."
    );
  }
}

export async function buildIosApp(target, options, env = {}) {
  const library = await onnxRuntimeDirectory(onnxRuntimes[target]);
  const build = spawnSync("npm", tauriIosBuildArgs(target, options, library), {
    cwd: ROOT,
    env: { ...process.env, ...env },
    stdio: "inherit",
  });
  if (build.error) throw build.error;
  if (build.status !== 0) throw new Error("The iOS build failed.");
}

export function appConfiguration() {
  return JSON.parse(
    readFileSync(resolve(ROOT, "src-tauri/tauri.conf.json"), "utf8")
  );
}
