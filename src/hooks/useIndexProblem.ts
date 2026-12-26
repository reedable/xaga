import type { IndexStatus } from "../platform/Platform";
import { useIndexStatus } from "../providers/IndexStatusContext";

/** What a view reads from the index: rows for lists and counts, or vectors for Text
 *  Search, related items, and Topic membership. */
export type IndexPart = "rows" | "vectors";

/** Why a view that needs the index cannot show everything. */
export type IndexProblem = "preparing" | "not_built" | "failed" | "incomplete";

function findIndexProblem(
  status: IndexStatus | undefined,
  part: IndexPart
): IndexProblem | undefined {
  if (!status || status.state === "off") return undefined;
  if (status.state !== "ready") return status.state;
  // Without its rows, an index has no vectors for them either.
  return status.missing === "rows" || status.missing === part
    ? "incomplete"
    : undefined;
}

/** Undefined while the index has all that the view needs, and while indexing is off. */
export function useIndexProblem(part: IndexPart): IndexProblem | undefined {
  return findIndexProblem(useIndexStatus(), part);
}
