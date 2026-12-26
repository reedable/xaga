import { useCallback } from "react";
import { errorCode } from "../platform/errors";
import { useErrorSink } from "./useErrorSink";

/** The index stopped being usable after the read was sent. Its status explains it. */
const statusCodes: ReadonlySet<string | undefined> = new Set([
  "library:indexing-disabled",
  "index:preparing",
  "index:not-built",
  "index:unavailable",
]);

/** Whether a read was refused because of the index status, and did not fail itself. */
export function isIndexStatusError(error: unknown): boolean {
  return statusCodes.has(errorCode(error));
}

/**
 * Reports failed reads of the index that no user action started. Many views and counts
 * read it at the same time, so the failures share one notification.
 */
export function useIndexReadErrors(): (error: unknown) => void {
  const { pushError } = useErrorSink();
  return useCallback(
    (error) => {
      if (!isIndexStatusError(error)) pushError(error, "index-read");
    },
    [pushError]
  );
}
