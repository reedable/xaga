import type { Site } from "./domain";

/** A known Site identity remains navigable when its derived membership is empty. */
export function emptySite(hostname: string, countPending = false): Site {
  return {
    __kind: "site",
    id: hostname,
    title: hostname,
    entryCount: 0,
    unreadCount: 0,
    savedCount: 0,
    ...(countPending && { countPending }),
  };
}
