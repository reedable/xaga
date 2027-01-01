import { createContext, useContext, type RefObject } from "react";

export const ReadingPaneContext = createContext<{
  activate: () => void;
  returnFocus: RefObject<(() => void) | null>;
  /** Shows the Sidebar with its Tags open, and moves focus there. */
  showTagsInSidebar: () => void;
  /** Where the toolbar puts the article's actions while the article is a drawer:
   *  beside the window buttons. */
  drawerActions: HTMLElement | null;
  /** Closes the article while it is a drawer. */
  dismiss?: () => void;
} | null>(null);

export function useReadingPane() {
  return useContext(ReadingPaneContext);
}
