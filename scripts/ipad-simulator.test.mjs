import assert from "node:assert/strict";
import test from "node:test";
import { chooseSimulator } from "./ipad-simulator.mjs";

const device = (name, state = "Shutdown", isAvailable = true) => ({
  name,
  udid: `${name} id`,
  state,
  isAvailable,
});
const runtime = (version) =>
  `com.apple.CoreSimulator.SimRuntime.iOS-${version}`;

test("chooses the running iPad, then one on the newest iOS", () => {
  const older = device("iPad older");
  const newer = device("iPad newer");
  const phone = device("iPhone", "Booted");
  const devices = {
    [runtime("9-3")]: [older],
    [runtime("27-3")]: [phone, device("iPad gone", "Shutdown", false), newer],
  };
  assert.equal(chooseSimulator(devices), newer);
  assert.equal(
    chooseSimulator({
      ...devices,
      [runtime("9-3")]: [{ ...older, state: "Booted" }],
    }).name,
    "iPad older"
  );
});

test("uses the requested simulator by name or identifier", () => {
  const phone = device("iPhone");
  const devices = { [runtime("27-3")]: [device("iPad", "Booted"), phone] };
  assert.equal(chooseSimulator(devices, "iPhone"), phone);
  assert.equal(chooseSimulator(devices, "iPhone id"), phone);
  assert.throws(() => chooseSimulator(devices, "Missing"), /Missing/);
});
