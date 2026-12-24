import { createContext, useContext } from "react";
import type { HtmlReaderView, NavigationState } from "../types";

export const NavigationContext = createContext<{
  state: NavigationState;
  selectCollectionState: (state: NavigationState) => void;
  replaceArticleView: (articleView: HtmlReaderView) => void;
} | null>(null);

export function useNavigationState() {
  const context = useContext(NavigationContext);
  if (!context)
    throw new Error(
      "useNavigationState must be used inside NavigationProvider"
    );
  return context;
}
