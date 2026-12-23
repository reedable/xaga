import { createContext, useContext, type RefObject } from "react";

export const ReadingPaneContext = createContext<{
  activate: () => void;
  returnFocus: RefObject<(() => void) | null>;
  /** Shows the Sidebar with its Tags open, and moves focus there. */
  showTagsInSidebar: () => void;
} | null>(null);

export function useReadingPane() {
  return useContext(ReadingPaneContext);
}
