import type { FeedRefreshFailure } from "./types";

export interface ErrorNotification {
  code: string;
  operation: string | null;
  target: string | null;
  message: string;
  severity: "error" | "warning";
  diagnosticId: string | null;
  detail: string;
  feedFailure: FeedRefreshFailure | null;
}
export interface ErrorGroup extends ErrorNotification {
  id: string;
  count: number;
  firstAt: number;
  lastAt: number;
  truncated: boolean;
}
export interface ErrorConsoleSnapshot {
  groups: ErrorGroup[];
  selectedId: string | null;
  revision: number;
}
