import { createContext, useContext } from "react";
import type { NavigationState } from "../types";

export type HistoryNavigation = {
  enabled: boolean;
  years: number[];
  /** Changes after a recorded visit and when History is cleared. */
  visitRevision: number;
  canGoBack: boolean;
  canGoForward: boolean;
  go: (forward: boolean) => Promise<void>;
  opened: (state: NavigationState, entryId: string) => void;
};

export const HistoryNavigationContext = createContext<HistoryNavigation | null>(
  null
);
export const useHistoryNavigation = () => useContext(HistoryNavigationContext);
