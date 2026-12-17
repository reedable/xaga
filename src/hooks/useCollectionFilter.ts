import { useContext } from "react";
import { CollectionFilterContext } from "../providers/CollectionFilterContext";

export function useCollectionFilter() {
  const context = useContext(CollectionFilterContext);
  if (!context)
    throw new Error(
      "useCollectionFilter must be used inside CollectionFilterProvider"
    );
  return context;
}
