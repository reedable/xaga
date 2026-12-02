import { createContext } from "react";
import type {
  EmbeddingStartupState,
  EmbeddingStartupStatus,
} from "../platform/Platform";

// Both contexts project the same status snapshot. Byte updates need not
// rerender consumers that only use embedding availability.
const EmbeddingStartupContext = createContext<EmbeddingStartupState>("loading");
export const EmbeddingStartupStatusContext =
  createContext<EmbeddingStartupStatus>({ state: "loading" });
export default EmbeddingStartupContext;
