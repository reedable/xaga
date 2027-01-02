import assert from "node:assert/strict";
import test from "node:test";
import { runInNewContext } from "node:vm";
import {
  firewallHelp,
  localNetworkAddress,
  randomUuidShim,
} from "./ipad-preview.mjs";

const entry = (address, internal = false, family = "IPv4") => ({
  address,
  family,
  internal,
});

test("serves on the local network, not loopback, a VPN, or a self-assigned address", () => {
  assert.equal(
    localNetworkAddress({
      lo0: [entry("127.0.0.1", true)],
      utun3: [entry("10.8.0.2")],
      en5: [entry("169.254.10.1")],
      en0: [entry("fe80::1", false, "IPv6"), entry("192.0.2.5")],
    }),
    "192.0.2.5"
  );
  assert.throws(
    () => localNetworkAddress({ lo0: [entry("127.0.0.1", true)] }),
    /--host/
  );
});

test("supplies version 4 UUIDs only where the browser has none", () => {
  const getRandomValues = (bytes) => crypto.getRandomValues(bytes);
  const missing = { getRandomValues };
  runInNewContext(randomUuidShim, { crypto: missing, Uint8Array });
  assert.match(
    missing.randomUUID(),
    /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/
  );

  const native = () => "native";
  const present = { getRandomValues, randomUUID: native };
  runInNewContext(randomUuidShim, { crypto: present, Uint8Array });
  assert.equal(present.randomUUID, native);
});

test("names the port in use and the Node program to allow in the firewall", () => {
  const help = firewallHelp("1500", "/opt/example/bin/node");
  assert.match(help, /1500/);
  assert.match(help, /\/opt\/example\/bin\/node/);
});
