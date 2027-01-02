import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import {
  onnxRuntimes,
  tauriIosBuildArgs,
  verifyChecksum,
} from "./ios-build.mjs";

test("passes the ONNX Runtime location through to Cargo", () => {
  const args = tauriIosBuildArgs("aarch64", ["--debug"], "/tmp/ONNX Runtime");
  assert.ok(args.indexOf("--debug") < args.lastIndexOf("--"));
  assert.ok(
    args
      .slice(args.lastIndexOf("--"))
      .includes('env.ORT_LIB_LOCATION="/tmp/ONNX Runtime"')
  );
});

test("rejects an ONNX Runtime download that does not match its checksum", () => {
  const data = Buffer.from("library");
  const sha256 = createHash("sha256").update(data).digest("hex");
  assert.doesNotThrow(() => verifyChecksum(data, sha256));
  assert.throws(
    () => verifyChecksum(data, onnxRuntimes.aarch64.sha256),
    /mismatch/
  );
});
