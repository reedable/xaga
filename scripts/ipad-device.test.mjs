import assert from "node:assert/strict";
import test from "node:test";
import {
  chooseDevice,
  chooseTeam,
  developmentIdentifier,
} from "./ipad-device.mjs";

const device = (
  name,
  { type = "iPad", state = "connected", reality } = {}
) => ({
  identifier: `${name} id`,
  deviceProperties: { name },
  connectionProperties: { tunnelState: state },
  hardwareProperties: {
    platform: "iOS",
    deviceType: type,
    reality,
    udid: `${name} udid`,
  },
});

test("chooses the one reachable iPad, never a simulator", () => {
  const devices = [
    device("Simulator", { reality: "simulated" }),
    device("Phone", { type: "iPhone" }),
    device("Away", { state: "unavailable" }),
    device("Mine", { state: "disconnected" }),
  ];
  assert.equal(chooseDevice(devices).name, "Mine");
  assert.equal(chooseDevice(devices, "Phone").name, "Phone");
  assert.throws(() => chooseDevice(devices, "Simulator"), /No device/);
  assert.throws(() => chooseDevice(devices, "Away"), /Away is not available/);
  assert.throws(
    () => chooseDevice([...devices, device("Second")]),
    /Mine, Second/
  );
});

test("uses the only Xcode team, and asks when there is none or a choice", () => {
  const one = { teamID: "TEAM1", teamName: "One" };
  const two = { teamID: "TEAM2", teamName: "Two" };
  assert.equal(chooseTeam({ a: [one], b: [one] }), "TEAM1");
  assert.equal(chooseTeam({ a: [one, two] }, "TEAM2"), "TEAM2");
  assert.throws(() => chooseTeam({}), /Sign in/);
  assert.throws(() => chooseTeam({ a: [one, two] }), /TEAM1.*TEAM2/);
});

test("never builds with the release app ID", () => {
  assert.notEqual(developmentIdentifier("app.example"), "app.example");
});
