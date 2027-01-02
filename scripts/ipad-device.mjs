// Builds and signs the iOS app, then installs and opens it on a connected iPad.

import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { ROOT } from "./alpha-icons.mjs";
import {
  appConfiguration,
  buildIosApp,
  requireXcodeProject,
} from "./ios-build.mjs";

// Apple ties an app ID to the account that first builds with it. A separate ID for
// these builds leaves the release ID free for the account that publishes Xaga.
export const developmentIdentifier = (identifier) => `${identifier}.dev`;

// Without a request, uses the only iPad that this Mac can reach.
export function chooseDevice(devices, requested) {
  const physical = devices
    .filter(
      ({ hardwareProperties: hardware }) =>
        hardware.platform === "iOS" && hardware.reality !== "simulated"
    )
    .map((device) => ({
      id: device.identifier,
      udid: device.hardwareProperties.udid,
      name: device.deviceProperties.name,
      type: device.hardwareProperties.deviceType,
      reachable: device.connectionProperties.tunnelState !== "unavailable",
    }));
  const matches = physical.filter(({ id, udid, name, type }) =>
    requested ? [id, udid, name].includes(requested) : type === "iPad"
  );
  const reachable = matches.filter((device) => device.reachable);
  if (reachable.length === 1) return reachable[0];
  if (reachable.length > 1) {
    throw new Error(
      `More than one iPad is connected. Pass --device with one of: ${reachable.map(({ name }) => name).join(", ")}.`
    );
  }
  throw new Error(
    matches.length > 0
      ? `${matches[0].name} is not available. Connect it by cable and unlock it.`
      : `No device matches ${requested ?? "iPad"}. Connect it by cable, unlock it, and trust this Mac.`
  );
}

// `teamsByAccount` is Xcode's own record of the teams of each signed-in account.
export function chooseTeam(teamsByAccount, requested) {
  if (requested) return requested;
  const teams = new Map(
    Object.values(teamsByAccount)
      .flat()
      .map(({ teamID, teamName }) => [teamID, teamName])
  );
  if (teams.size === 1) return [...teams.keys()][0];
  if (teams.size === 0) {
    throw new Error(
      "Xcode has no Apple account. Sign in to one in Xcode's settings, or pass --team."
    );
  }
  throw new Error(
    `Xcode has more than one team. Pass --team with one of: ${[...teams].map(([id, name]) => `${id} (${name})`).join(", ")}.`
  );
}

function xcodeTeams() {
  try {
    const preferences = execFileSync(
      "defaults",
      ["export", "com.apple.dt.Xcode", "-"],
      { maxBuffer: 1 << 28 }
    );
    return JSON.parse(
      execFileSync(
        "plutil",
        ["-extract", "IDEProvisioningTeamByIdentifier", "json", "-o", "-", "-"],
        {
          input: preferences,
          encoding: "utf8",
          stdio: ["pipe", "pipe", "ignore"],
        }
      )
    );
  } catch {
    return {};
  }
}

function connectedDevices() {
  const directory = mkdtempSync(join(tmpdir(), "xaga-devices-"));
  try {
    const output = join(directory, "devices.json");
    execFileSync("xcrun", [
      "devicectl",
      "list",
      "devices",
      "--json-output",
      output,
    ]);
    return JSON.parse(readFileSync(output, "utf8")).result.devices;
  } finally {
    rmSync(directory, { recursive: true });
  }
}

async function main() {
  const { values } = parseArgs({
    options: {
      device: { type: "string" },
      team: { type: "string" },
      "build-only": { type: "boolean", default: false },
    },
  });
  requireXcodeProject();
  const { identifier: releaseIdentifier, productName } = appConfiguration();
  const identifier = developmentIdentifier(releaseIdentifier);
  const options = [
    "--archive-only",
    "--config",
    JSON.stringify({ identifier }),
  ];
  if (values["build-only"]) {
    await buildIosApp("aarch64", [...options, "--no-sign"]);
    return;
  }

  const device = chooseDevice(connectedDevices(), values.device);
  const team = chooseTeam(
    xcodeTeams(),
    values.team ?? process.env.APPLE_DEVELOPMENT_TEAM
  );
  await buildIosApp("aarch64", options, {
    APPLE_DEVELOPMENT_TEAM: team,
  });

  const devicectl = (...args) =>
    execFileSync("xcrun", ["devicectl", "device", ...args], {
      stdio: "inherit",
    });
  const app = `src-tauri/gen/apple/build/xaga_iOS.xcarchive/Products/Applications/${productName}.app`;
  devicectl("install", "app", "--device", device.id, resolve(ROOT, app));
  devicectl(
    "process",
    "launch",
    "--terminate-existing",
    "--device",
    device.id,
    identifier
  );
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
