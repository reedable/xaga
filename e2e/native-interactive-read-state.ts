import { getCurrentWindow } from "@tauri-apps/api/window";
import { TauriPlatform } from "../src/platform/TauriPlatform";

const id = "interactive-read-state";
const platform = new TauriPlatform();
const readState = document.querySelector<HTMLOutputElement>("#read-state")!;

async function verify() {
  const stop = await platform.onUnreadChanged((entry) => {
    if (entry.id === id && !entry.isUnread) {
      readState.value = "read";
      void getCurrentWindow().setTitle("PASS: committed read state received");
    }
  });
  window.addEventListener("pagehide", stop, { once: true });
  // Only the committed event updates the display in this fixture.
  await platform.markEntryRead(new AbortController().signal, id);
}

void verify().catch((error: unknown) => {
  void getCurrentWindow().setTitle(`FAIL: ${String(error)}`);
});
