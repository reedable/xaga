import { createContext, useContext } from "react";
import type { IndexStatus } from "../platform/Platform";

/** `undefined` until the status has been read. */
export const IndexStatusContext = createContext<IndexStatus | undefined>(
  undefined
);

/** Whether lists, counts, and saved vectors can be read. Text Search also needs the
 *  search model: see `useEmbeddingStartupState`. */
export function useIndexStatus(): IndexStatus | undefined {
  return useContext(IndexStatusContext);
}
