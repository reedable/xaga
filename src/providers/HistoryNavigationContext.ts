import { createContext, useContext } from "react";
import type { HtmlReaderView, NavigationState } from "../types";

export type HistoryNavigation = {
  enabled: boolean;
  /** Undefined until they have loaded. */
  years?: number[];
  /** Changes after a recorded visit and when History is cleared. */
  visitRevision: number;
  canGoBack: boolean;
  canGoForward: boolean;
  go: (forward: boolean) => Promise<void>;
  opened: (
    state: NavigationState,
    entryId: string,
    shownView?: HtmlReaderView
  ) => void;
  /** The view saved with a visit after a displayed History list was read. */
  findVisitView: (
    entryId: string,
    visitedAt: string
  ) => HtmlReaderView | undefined;
};

export const HistoryNavigationContext = createContext<HistoryNavigation | null>(
  null
);
export const useHistoryNavigation = () => useContext(HistoryNavigationContext);
