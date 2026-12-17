import { useCallback, useState } from "react";

const CLEARED = { filter: "", unreadOnly: false, savedOnly: false };

export function useSidebarFilter(library: string) {
  const [state, setState] = useState({ library, ...CLEARED });
  const { filter, unreadOnly, savedOnly } =
    state.library === library ? state : CLEARED;

  const update = useCallback(
    (change: Partial<typeof CLEARED>) =>
      setState((current) => ({
        ...(current.library === library ? current : CLEARED),
        ...change,
        library,
      })),
    [library]
  );
  const setFilter = useCallback(
    (value: string) => update({ filter: value }),
    [update]
  );
  const setUnreadOnly = useCallback(
    (value: boolean) => update({ unreadOnly: value }),
    [update]
  );
  const setSavedOnly = useCallback(
    (value: boolean) => update({ savedOnly: value }),
    [update]
  );

  return {
    filter,
    setFilter,
    unreadOnly,
    setUnreadOnly,
    savedOnly,
    setSavedOnly,
  };
}
