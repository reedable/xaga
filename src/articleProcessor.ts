import { invoke } from "@tauri-apps/api/core";
import { processEntry, type LoaderFavicon } from "./text/entryWorker";
import type { ArticleDiagnosticStep } from "./types";

async function processCapture() {
  const { url, html, favicon, use_declared_favicon } = await invoke<{
    url: string;
    html: string;
    favicon: LoaderFavicon | null;
    use_declared_favicon: boolean;
  }>("read_processor_capture");

  const phases: ArticleDiagnosticStep[] = [];
  const article = await processEntry(
    url,
    html,
    favicon,
    (step) => phases.push(step),
    use_declared_favicon
  ).catch(() => null);
  await invoke("receive_processed_article", { phases, article });
}

void processCapture();
