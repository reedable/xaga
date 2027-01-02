// Builds the iOS app, then installs and opens it in an iPad simulator.
// Installing over an existing copy keeps the library inside it.

import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { ROOT } from "./alpha-icons.mjs";
import {
  appConfiguration,
  buildIosApp,
  requireXcodeProject,
} from "./ios-build.mjs";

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
  requireXcodeProject();
  const simctl = (...args) =>
    execFileSync("xcrun", ["simctl", ...args], { encoding: "utf8" });
  const { devices } = JSON.parse(simctl("list", "devices", "--json"));
  const device = chooseSimulator(devices, values.device);

  await buildIosApp("aarch64-sim", ["--debug"]);
  const { identifier, productName } = appConfiguration();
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
