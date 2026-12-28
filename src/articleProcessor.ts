import { invoke } from "@tauri-apps/api/core";
import { processorInputSchema } from "./platform/native/generated/schemas";
import { processEntry } from "./text/entryWorker";
import { sanitizeFeedHtml } from "./text/sanitizeFeedHtml";
import type { ArticleDiagnosticStep } from "./types";

async function processCapture() {
  const input = processorInputSchema.parse(
    await invoke("read_processor_capture")
  );
  if (input.kind === "feed") {
    let feed = null;
    try {
      feed = sanitizeFeedHtml(input);
    } catch {
      // Rust reports the missing result as a failed refresh.
    }
    await invoke("receive_sanitized_feed", { feed });
    return;
  }

  const { url, html, favicon, useDeclaredFavicon } = input;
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
