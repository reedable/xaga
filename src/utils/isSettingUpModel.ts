import type { EmbeddingStartupState } from "../platform/Platform";

/** Whether Xaga is downloading, checking, installing, or starting the search model. */
export function isSettingUpModel(state: EmbeddingStartupState): boolean {
  return (
    state === "downloading" ||
    state === "validating" ||
    state === "installing" ||
    state === "initializing"
  );
}
