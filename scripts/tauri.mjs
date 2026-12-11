import { spawn } from "node:child_process";
import { once } from "node:events";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const cli = require.resolve("@tauri-apps/cli/tauri.js");
const args = process.argv.slice(2);
const development = args[0] === "dev";
const restartCode = 75;
const env = development
  ? { ...process.env, XAGA_DEV_RESTART_CODE: String(restartCode) }
  : process.env;

let child;
let interrupted = false;
function interrupt() {
  interrupted = true;
  child?.kill("SIGINT");
}

process.on("SIGINT", interrupt);
process.on("SIGTERM", interrupt);

try {
  while (!interrupted) {
    child = spawn(process.execPath, [cli, ...args], { env, stdio: "inherit" });
    const [code] = await once(child, "exit");
    child = undefined;
    if (interrupted || !development || code !== restartCode) {
      process.exitCode = code ?? (interrupted ? 130 : 1);
      break;
    }
    console.log("Relaunching Xaga with the selected library.");
  }
} catch (error) {
  console.error("Could not start the Tauri CLI:", error.message);
  process.exitCode = 1;
} finally {
  process.off("SIGINT", interrupt);
  process.off("SIGTERM", interrupt);
}
