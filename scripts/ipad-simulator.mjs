// Builds the iOS app, then installs and opens it in an iPad simulator.
// Installing over an existing copy keeps the library inside it.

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
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { ROOT } from "./alpha-icons.mjs";

// The pinned ort-sys release has no iOS library. This is the static ONNX Runtime
// that ort-sys 2.0.0-rc.15 publishes for the simulator, with the checksum from its
// build/download/dist.tsv.
export const onnxRuntime = {
  url: "https://cdn.pyke.io/0/pyke:ort-rs/ms@1.31.0/aarch64-apple-ios-sim+coreml.tar.lzma2",
  sha256: "b16714ab5dd8e39e09677b14d4badcb90388e12d036349cd813f885cabfb8736",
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

async function onnxRuntimeDirectory() {
  const directory = resolve(ROOT, "target/ios-onnxruntime", onnxRuntime.sha256);
  const library = resolve(directory, "libonnxruntime.a");
  if (existsSync(library)) return directory;

  console.log("Downloading ONNX Runtime for the iOS simulator");
  const response = await fetch(onnxRuntime.url);
  if (!response.ok) {
    throw new Error(`ONNX Runtime download failed: HTTP ${response.status}.`);
  }
  const data = Buffer.from(await response.arrayBuffer());
  verifyChecksum(data, onnxRuntime.sha256);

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

export function tauriIosBuildArgs(onnxRuntimePath) {
  return [
    "run",
    "tauri",
    "--",
    "ios",
    "build",
    "--debug",
    "--target",
    "aarch64-sim",
    "--ci",
    "--",
    "--config",
    `env.ORT_LIB_LOCATION=${JSON.stringify(onnxRuntimePath)}`,
  ];
}

// Without a request, prefers a running iPad, then one on the newest iOS.
export function chooseSimulator(devicesByRuntime, requested) {
  const version = (runtime) =>
    runtime
      .match(/iOS-(\d+)-(\d+)/)
      ?.slice(1)
      .map(Number) ?? [0, 0];
  const devices = Object.entries(devicesByRuntime)
    .filter(([runtime]) => runtime.includes(".iOS-"))
    .sort(([a], [b]) => {
      const [x, y] = [version(a), version(b)];
      return y[0] - x[0] || y[1] - x[1];
    })
    .flatMap(([, entries]) => entries)
    .filter(({ isAvailable }) => isAvailable);
  const matches = devices.filter(({ name, udid }) =>
    requested
      ? name === requested || udid === requested
      : name.startsWith("iPad")
  );
  const chosen = matches.find(({ state }) => state === "Booted") ?? matches[0];
  if (!chosen) {
    throw new Error(
      `No available simulator matches ${requested ?? "iPad"}. Add one in Xcode.`
    );
  }
  return chosen;
}

async function main() {
  const { values } = parseArgs({ options: { device: { type: "string" } } });
  if (!existsSync(resolve(ROOT, "src-tauri/gen/apple/project.yml"))) {
    throw new Error(
      "The Xcode project is missing. Run `npm run tauri -- ios init` first."
    );
  }
  const simctl = (...args) =>
    execFileSync("xcrun", ["simctl", ...args], { encoding: "utf8" });
  const { devices } = JSON.parse(simctl("list", "devices", "--json"));
  const device = chooseSimulator(devices, values.device);

  const build = spawnSync(
    "npm",
    tauriIosBuildArgs(await onnxRuntimeDirectory()),
    { cwd: ROOT, stdio: "inherit" }
  );
  if (build.error) throw build.error;
  if (build.status !== 0) {
    process.exitCode = build.status ?? 1;
    return;
  }

  const { identifier, productName } = JSON.parse(
    readFileSync(resolve(ROOT, "src-tauri/tauri.conf.json"), "utf8")
  );
  if (device.state !== "Booted") simctl("boot", device.udid);
  simctl("bootstatus", device.udid);
  simctl(
    "install",
    device.udid,
    resolve(ROOT, `src-tauri/gen/apple/build/arm64-sim/${productName}.app`)
  );
  simctl("launch", "--terminate-running-process", device.udid, identifier);
  const developer = execFileSync("xcode-select", ["-p"], {
    encoding: "utf8",
  }).trim();
  // Xcode 27 shows simulators in Device Hub. Earlier versions use Simulator.
  const viewer = [
    resolve(developer, "../Applications/DeviceHub.app"),
    resolve(developer, "Applications/Simulator.app"),
  ].find(existsSync);
  if (viewer) execFileSync("open", [viewer]);
  console.log(`Opened ${productName} on ${device.name}.`);
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(process.argv[1]).href
) {
  try {
    await main();
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
