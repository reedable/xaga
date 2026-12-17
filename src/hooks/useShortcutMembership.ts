import { useEffect, useMemo, useState } from "react";
import { onSavedStateChanged } from "../events/savedChanges";
import { pinKey } from "../pins";
import { usePlatform } from "../platform/Platform";
import { debounced } from "../utils/Decorator";
import type { ShortcutNode } from "../utils/projectPinTree";
import { useErrorSink } from "./useErrorSink";
import { subscribe } from "./useEvents";
import { historyPeriodFromId, type HistoryPeriod } from "../readingHistory";

type Member =
  | { key: string; type: "tag"; id: string }
  | { key: string; type: "history"; period: HistoryPeriod };

function members(nodes: ShortcutNode[], filter: "unread" | "saved"): Member[] {
  return nodes.flatMap((node): Member[] => {
    if (node.children) return members(node.children, filter);
    const { reference, target } = node;
    if (!target) return [];
    const key = pinKey(reference);
    if (reference.type === "tag")
      // A Tag shortcut already carries its Saved count.
      return filter === "unread"
        ? [{ key, type: "tag", id: reference.id }]
        : [];
    const period =
      reference.type === "history"
        ? historyPeriodFromId(reference.id)
        : undefined;
    return period ? [{ key, type: "history", period }] : [];
  });
}

/**
 * Decides which shortcuts without a count the Unread or Saved filter keeps: those
 * whose list would show an article under it. For Unread, a Tag counts its unread
 * articles, and a History period is kept when it lists any article, because the
 * History list treats Unread as All. For Saved, a History period is kept when it
 * lists a Saved article. The returned keys are `pinKey` values; the counts are not
 * displayed.
 */
export function useShortcutMembership(
  nodes: ShortcutNode[],
  filter: "unread" | "saved",
  enabled: boolean
): ReadonlySet<string> {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const serialized = useMemo(
    () => JSON.stringify(enabled ? members(nodes, filter) : []),
    [nodes, filter, enabled]
  );
  const [listed, setListed] = useState<{
    serialized: string;
    keys: ReadonlySet<string>;
  }>({ serialized: "[]", keys: new Set() });

  useEffect(() => {
    const targets: Member[] = JSON.parse(serialized);
    if (!targets.length) return;
    const controller = new AbortController();
    let revision = 0;
    const refresh = async () => {
      const request = ++revision;
      try {
        const asOf = new Date().toISOString();
        const results = await Promise.all(
          targets.map(async (member) =>
            member.type === "tag"
              ? (await platform.countTagUnread(controller.signal, [
                  member.id,
                ])) > 0
              : (
                  await platform.listHistoryEntries(
                    controller.signal,
                    member.period,
                    asOf,
                    null,
                    filter === "saved",
                    ""
                  )
                ).entries.length > 0
          )
        );
        if (!controller.signal.aborted && request === revision)
          setListed({
            serialized,
            keys: new Set(
              targets.flatMap((member, i) => (results[i] ? [member.key] : []))
            ),
          });
      } catch (error) {
        if (!controller.signal.aborted && request === revision)
          pushError(error);
      }
    };
    void refresh();
    const refreshLater = debounced(refresh, { wait: 400 });
    const stops = [
      filter === "saved"
        ? onSavedStateChanged(platform, refreshLater)
        : subscribe(() => platform.onUnreadChanged(refreshLater)),
      subscribe(() => platform.onEmbeddingsChanged(refreshLater)),
      subscribe(() => platform.onReadingHistoryCleared(refreshLater)),
    ];
    return () => {
      controller.abort();
      stops.forEach((stop) => stop());
    };
  }, [filter, platform, pushError, serialized]);

  return listed.serialized === serialized ? listed.keys : EMPTY;
}

const EMPTY: ReadonlySet<string> = new Set();
