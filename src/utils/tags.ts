import type { Tag, TagMerge } from "../domain";

// Match Rust's per-character Unicode lowercase conversion for tag identity.
export function tagNameComparison(name: string) {
  return Array.from(name.trim(), (character) => character.toLowerCase()).join(
    ""
  );
}

// Retained committed mappings carry history selections through successive merges.
export function resolveMergedTagIds(ids: Iterable<string>, merges: TagMerge[]) {
  const redirects = new Map<string, string>();
  for (const merge of merges) {
    for (const id of [merge.sourceId, merge.destinationId]) {
      if (id !== merge.survivorId) redirects.set(id, merge.survivorId);
    }
  }
  return [
    ...new Set(
      [...ids].map((id) => {
        const seen = new Set<string>();
        while (redirects.has(id) && !seen.has(id)) {
          seen.add(id);
          id = redirects.get(id)!;
        }
        return id;
      })
    ),
  ];
}

/** The definition a Tag shortcut resolves to; a merge in progress resolves to its survivor. */
export function findPinnedTag(
  id: string,
  tags: Tag[],
  merging: TagMerge[] = []
): Tag | undefined {
  const merge = merging.find(
    (item) => item.sourceId === id || item.destinationId === id
  );
  const resolved = merge?.survivorId ?? id;
  return tags.find((tag) => tag.id === resolved);
}

export function retainTagMerges(current: TagMerge[], incoming: TagMerge[]) {
  const losingId = (merge: TagMerge) =>
    merge.sourceId === merge.survivorId ? merge.destinationId : merge.sourceId;
  const merges = new Map(current.map((merge) => [losingId(merge), merge]));
  for (const merge of incoming) merges.set(losingId(merge), merge);
  return [...merges.values()];
}

export type TagGroup = { key: string; tags: Tag[] };

const compareNames = (a: string, b: string) => a.localeCompare(b);

// Groups tags by their first Unicode code point, lowercased as tag identity is.
// Names are not normalized. Groups for symbols (neither a letter nor a decimal
// digit) come first; all groups and their tags use the Inspector's comparator.
export function groupTagsByFirstCharacter(tags: Tag[]): TagGroup[] {
  const groups = new Map<string, Tag[]>();
  for (const tag of tags) {
    const codePoint = tag.name.codePointAt(0);
    const key =
      codePoint === undefined
        ? ""
        : String.fromCodePoint(codePoint).toLowerCase();
    const group = groups.get(key);
    if (group) group.push(tag);
    else groups.set(key, [tag]);
  }
  const isSymbol = (key: string) => !/^[\p{L}\p{Nd}]/u.test(key);
  const keys = [...groups.keys()].sort(compareNames);
  return [
    ...keys.filter(isSymbol),
    ...keys.filter((key) => !isSymbol(key)),
  ].map((key) => ({
    key,
    tags: groups.get(key)!.sort((a, b) => compareNames(a.name, b.name)),
  }));
}
