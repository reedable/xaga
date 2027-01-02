// Serves the browser capture of Xaga on the local network, for an iPad or iPhone.

import { networkInterfaces } from "node:os";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { createServer } from "vite";
import { ROOT } from "./alpha-icons.mjs";

// Safari has no crypto.randomUUID on a plain-HTTP page, and Xaga does not start without it.
export const randomUuidShim = `if (!crypto.randomUUID) crypto.randomUUID = () => {
  const b = crypto.getRandomValues(new Uint8Array(16));
  b[6] = (b[6] & 15) | 64;
  b[8] = (b[8] & 63) | 128;
  const h = [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
  return [h.slice(0, 8), h.slice(8, 12), h.slice(12, 16), h.slice(16, 20), h.slice(20)].join("-");
};`;

export function localNetworkAddress(interfaces = networkInterfaces()) {
  const addresses = Object.entries(interfaces)
    .filter(([name]) => name.startsWith("en"))
    .flatMap(([, entries]) => entries)
    .filter(({ family, internal }) => family === "IPv4" && !internal)
    .map(({ address }) => address)
    .filter((address) => !address.startsWith("169.254."));
  if (addresses.length === 0) {
    throw new Error(
      "This Mac has no local network address. Connect to the iPad's network, or pass --host."
    );
  }
  return addresses[0];
}

async function main() {
  const { values } = parseArgs({
    options: {
      host: { type: "string" },
      port: { type: "string", default: "1430" },
    },
  });
  const server = await createServer({
    root: ROOT,
    mode: "capture",
    server: {
      host: values.host ?? localNetworkAddress(),
      port: Number(values.port),
      strictPort: true,
    },
    plugins: [
      {
        name: "ipad-preview-random-uuid",
        transformIndexHtml: () => [
          { tag: "script", children: randomUuidShim, injectTo: "head-prepend" },
        ],
      },
    ],
  });
  await server.listen();
  server.printUrls();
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
