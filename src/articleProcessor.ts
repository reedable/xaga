import { invoke } from "@tauri-apps/api/core";
import { processorCaptureSchema } from "./platform/native/generated/schemas";
import { processEntry } from "./text/entryWorker";
import type { ArticleDiagnosticStep } from "./types";

async function processCapture() {
  const { url, html, favicon, useDeclaredFavicon } =
    processorCaptureSchema.parse(await invoke("read_processor_capture"));

  const phases: ArticleDiagnosticStep[] = [];
  const article = await processEntry(
    url,
    html,
    favicon,
    (step) => phases.push(step),
    useDeclaredFavicon
  ).catch(() => null);
  await invoke("receive_processed_article", { phases, article });
}

void processCapture();
