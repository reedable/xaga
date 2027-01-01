import { useCallback, useContext } from "react";
import AppearanceContext from "../../providers/AppearanceContext";
import { isIos } from "../../utils/isIos";

/** Hides the Sidebar after the user selects something in it. Only iOS does this,
 *  to give its smaller screen to the list and the article. */
export function useHideSidebarOnIos() {
  const setShowSidebar = useContext(AppearanceContext)?.setShowSidebar;
  return useCallback(() => {
    if (isIos) setShowSidebar?.(false);
  }, [setShowSidebar]);
}
