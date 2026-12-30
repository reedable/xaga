import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { createElement, useLayoutEffect } from "react";
import { createRoot } from "react-dom/client";
import CollectionCount from "../src/components/sidebar/CollectionCount";
import { useAllEntitiesCounts } from "../src/hooks/useAllEntitiesCounts";
import { PlatformContext } from "../src/platform/Platform";
import { TauriPlatform } from "../src/platform/TauriPlatform";
import { CollectionFilterContext } from "../src/providers/CollectionFilterContext";
import { AllEntitiesCountsProvider } from "../src/providers/AllEntitiesCountsProvider";
import ErrorSinkProvider from "../src/providers/ErrorSinkProvider";
import { IndexStatusProvider } from "../src/providers/IndexStatusProvider";

const id = "interactive-read-state";
const readState = document.querySelector<HTMLOutputElement>("#read-state")!;
const probeWindow = getCurrentWindow();
let countIpcMs = 0;

class TimingPlatform extends TauriPlatform {
  override async getAllEntitiesCounts() {
    const started = performance.now();
    const counts = await super.getAllEntitiesCounts();
    countIpcMs = performance.now() - started;
    return counts;
  }
}

const platform = new TimingPlatform();

async function verify(countVisible: Promise<number>) {
  let receive!: (timestamp: number) => void;
  const event = new Promise<number>((resolve) => {
    receive = resolve;
  });
  const stop = await platform.onUnreadChanged((entries) => {
    if (entries.some((entry) => entry.id === id && !entry.isUnread)) {
      readState.value = "read";
      receive(performance.now());
    }
  });
  try {
    // The native clock sample happened between these two WebKit timestamps.
    const clockRequested = performance.now();
    const [nativeSample] = await invoke<[number, number | null]>(
      "read_state_probe_clock"
    );
    const clockReceived = performance.now();
    const started = performance.now();
    await platform.markEntryRead(new AbortController().signal, id);
    const commandReturned = performance.now();
    const [eventReceived, countCommitted] = await Promise.all([
      event,
      countVisible,
    ]);
    const [, emitted] = await invoke<[number, number | null]>(
      "read_state_probe_clock"
    );
    if (emitted === null) throw new Error("Missing native event timestamp");
    if (emitted < nativeSample) {
      throw new Error("Native event timestamp predates clock calibration");
    }
    const nativeElapsed = emitted - nativeSample;
    const deliveryLower = Math.max(
      0,
      eventReceived - clockReceived - nativeElapsed
    );
    const deliveryUpper = eventReceived - clockRequested - nativeElapsed;
    const ms = (time: number) => time.toFixed(3);
    await probeWindow.setTitle(
      `PASS: committed read state and count received command_ms=${ms(commandReturned - started)} event_ms=${ms(eventReceived - started)} delivery_lower_ms=${ms(deliveryLower)} delivery_upper_ms=${ms(deliveryUpper)} count_ipc_ms=${ms(countIpcMs)} count_dom_ms=${ms(countCommitted - started)}`
    );
  } finally {
    stop();
  }
}

let countCommitted!: (timestamp: number) => void;
const countVisible = new Promise<number>((resolve) => {
  countCommitted = resolve;
});

function CountProbe() {
  const counts = useAllEntitiesCounts();
  const unread = counts?.unreadCount;
  useLayoutEffect(() => {
    if (unread === 1) {
      void verify(countVisible).catch((error: unknown) => {
        void probeWindow.setTitle(`FAIL: ${String(error)}`);
      });
    } else if (unread === 0) {
      countCommitted(performance.now());
    }
  }, [unread]);
  return createElement(CollectionCount, {
    collection: counts ?? { unreadCount: 0, savedCount: 0 },
  });
}

createRoot(document.querySelector("#counts")!).render(
  createElement(
    PlatformContext.Provider,
    { value: platform },
    createElement(ErrorSinkProvider, {
      children: createElement(
        CollectionFilterContext.Provider,
        {
          value: {
            filter: "unread",
            countKind: "unread",
            countAll: false,
            setFilter: () => {},
            libraryFilter: { tagIds: [], text: "" },
            libraryFiltering: false,
            setLibraryFilter: () => {},
            heldOrder: { settlesAt: 0, sections: new Map() },
          },
        },
        createElement(IndexStatusProvider, {
          children: createElement(AllEntitiesCountsProvider, {
            children: createElement(CountProbe),
          }),
        })
      ),
    })
  )
);
