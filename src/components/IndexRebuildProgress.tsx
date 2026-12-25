import { LinearProgress } from "@mui/material";
import type { RebuildState } from "../platform/Platform";

/** The stage of a rebuild, how much of it is done, and what is incomplete until then. */
export function IndexRebuildProgress({ rebuild }: { rebuild: RebuildState }) {
  const counted = rebuild.state === "rows" || rebuild.state === "vectors";
  return (
    <span data-testid="index-rebuild-progress" data-state={rebuild.state}>
      {rebuild.state === "preparing" && "Deleting the index…"}
      {rebuild.state === "rows" &&
        "Adding saved items to the new index. Lists and counts are incomplete."}
      {rebuild.state === "vectors" &&
        "Preparing search. Text Search, related items, and Topics are incomplete."}
      {counted && (
        // The stage is announced. The count changes too often for that.
        <span aria-live="off">
          {" "}
          {rebuild.done.toLocaleString()} of {rebuild.total.toLocaleString()}{" "}
          done.
        </span>
      )}
      <LinearProgress
        aria-label="Index rebuild progress"
        variant={counted ? "determinate" : "indeterminate"}
        value={
          counted && rebuild.total > 0
            ? (rebuild.done / rebuild.total) * 100
            : 0
        }
        sx={{
          display: "none",
          marginTop: "0.25rem",
          "@media (prefers-reduced-motion: no-preference)": {
            display: "block",
          },
        }}
      />
    </span>
  );
}
