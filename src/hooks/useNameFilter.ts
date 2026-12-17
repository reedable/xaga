import { useCallback, useState } from "react";

/** The text that Collection names must contain. A change of library clears it. */
export function useNameFilter(library: string) {
  const [state, setState] = useState({ library, text: "" });
  const setNameFilter = useCallback(
    (text: string) => setState({ library, text }),
    [library]
  );
  return {
    nameFilter: state.library === library ? state.text : "",
    setNameFilter,
  };
}
