import { useCallback, useState } from "react";

export function useSidebarFilter(library: string) {
  const [state, setState] = useState({
    library,
    filter: "",
    unreadOnly: false,
  });
  const filter = state.library === library ? state.filter : "";
  const unreadOnly = state.library === library && state.unreadOnly;

  const setFilter = useCallback(
    (value: string) =>
      setState((current) => ({
        library,
        filter: value,
        unreadOnly: current.library === library && current.unreadOnly,
      })),
    [library]
  );

  const setUnreadOnly = useCallback(
    (value: boolean) =>
      setState((current) => ({
        library,
        filter: current.library === library ? current.filter : "",
        unreadOnly: value,
      })),
    [library]
  );

  return { filter, setFilter, unreadOnly, setUnreadOnly };
}
