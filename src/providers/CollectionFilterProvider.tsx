import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { CollectionFilter } from "../collectionFilter";
import { useEmbeddingStartupState } from "../hooks/useEmbeddingStartupState";
import { useErrorSink } from "../hooks/useErrorSink";
import { subscribe } from "../hooks/useEvents";
import { usePlatform } from "../platform/Platform";
import { CollectionFilterContext } from "./CollectionFilterContext";

/**
 * Owns the Unread, Saved, or All choice for this session. The native View menu
 * requests a change here and is told the result, so it cannot differ.
 */
export function CollectionFilterProvider({
  children,
}: {
  children: ReactNode;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const startup = useEmbeddingStartupState();
  const [filter, setFilter] = useState<CollectionFilter>("all");

  useEffect(
    () => subscribe(() => platform.onCollectionFilterSelected(setFilter)),
    [platform]
  );
  useEffect(() => {
    void platform.setCollectionFilterMenu(filter).catch(pushError);
  }, [filter, platform, pushError]);

  // Every count reads zero until the index opens.
  const counted = startup !== "disabled" && startup !== "initializing";
  const countKind = counted && filter !== "all" ? filter : null;
  const value = useMemo(
    () => ({ filter, setFilter, countKind }),
    [filter, countKind]
  );
  return (
    <CollectionFilterContext.Provider value={value}>
      {children}
    </CollectionFilterContext.Provider>
  );
}
