import { useEffect, useRef } from "react";
import { usePlatform } from "../platform/Platform";
import { useErrorSink } from "../hooks/useErrorSink";
import useRouter from "../hooks/useRouter";

/**
 * Connects the native History menu's Back and Forward commands to the main
 * window's navigation, the same history the toolbar buttons use.
 */
export default function HistoryNavigationMenu() {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const { canGoBack, canGoForward, goBack, goForward } = useRouter();
  const current = useRef({ canGoBack, canGoForward, goBack, goForward });
  useEffect(() => {
    current.current = { canGoBack, canGoForward, goBack, goForward };
  }, [canGoBack, canGoForward, goBack, goForward]);

  useEffect(() => {
    let active = true;
    let stop: (() => void) | undefined;
    void platform
      .onHistoryNavigate((direction) => {
        if (!active) return;
        const state = current.current;
        if (direction === "back" && state.canGoBack) void state.goBack();
        if (direction === "forward" && state.canGoForward)
          void state.goForward();
      })
      .then((unlisten) => {
        if (active) stop = unlisten;
        else unlisten();
      })
      .catch(pushError);
    return () => {
      active = false;
      stop?.();
    };
  }, [platform, pushError]);

  useEffect(() => {
    void platform
      .setHistoryNavigation({ canGoBack, canGoForward })
      .catch(pushError);
  }, [platform, pushError, canGoBack, canGoForward]);

  return null;
}
