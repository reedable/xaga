import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { onArticleMoved, onTrashEmptied } from "../events/trash";
import { useEmbeddingStartupState } from "../hooks/useEmbeddingStartupState";
import { useErrorSink } from "../hooks/useErrorSink";
import { subscribe } from "../hooks/useEvents";
import { errorCode } from "../platform/errors";
import { usePlatform } from "../platform/Platform";
import type { SmartFolder, SmartFolderEdit } from "../smartFolders";
import { debounced } from "../utils/Decorator";
import {
  SmartFoldersContext,
  type SmartFolderStatus,
} from "./SmartFoldersContext";

export default function SmartFoldersProvider({
  children,
}: {
  children: ReactNode;
}) {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const [folders, setFolders] = useState<SmartFolder[]>([]);
  const [hasLoaded, setHasLoaded] = useState(false);
  const [status, setStatus] = useState(new Map<string, SmartFolderStatus>());
  const [editing, setEditing] = useState<SmartFolder | null>();
  const [revision, setRevision] = useState(0);

  const refresh = useCallback(async () => {
    const result = await platform.listSmartFolders(
      new AbortController().signal
    );
    setFolders(result);
    setHasLoaded(true);
  }, [platform]);

  useEffect(() => {
    if (!indexing) return;
    const recount = () => setRevision((value) => value + 1);
    const recountLater = debounced(async () => recount(), { wait: 400 });
    const stops = [
      subscribe(() =>
        platform.onSmartFoldersChanged(() => {
          void refresh().catch(pushError);
        })
      ),
      subscribe(() => platform.onUnreadChanged(recountLater)),
      subscribe(() => platform.onBookmarkChanged(recountLater)),
      subscribe(() => platform.onEmbeddingsChanged(recountLater)),
      subscribe(() => platform.onAnnotationChanged(recountLater)),
      subscribe(() => platform.onAnnotationReplaced(recountLater)),
      subscribe(() => platform.onAnnotationRemoved(recountLater)),
      subscribe(() => platform.onEntryTagsChanged(recountLater)),
      subscribe(() => platform.onAnnotationTagsChanged(recountLater)),
      // Retiring a Tag rewrites the folders that referenced it.
      subscribe(() =>
        platform.onTagsChanged(() => {
          void refresh().catch(pushError);
          recountLater();
        })
      ),
      onArticleMoved(recountLater),
      onTrashEmptied(recountLater),
    ];
    void platform
      .listSmartFolders(new AbortController().signal)
      .then((result) => {
        setFolders(result);
        setHasLoaded(true);
      }, pushError);
    return () => stops.forEach((stop) => stop());
  }, [indexing, platform, refresh, pushError]);

  // One folder at a time: each count reads the saved files.
  useEffect(() => {
    if (!indexing) return;
    const controller = new AbortController();
    void (async () => {
      for (const folder of folders) {
        let next: SmartFolderStatus | undefined;
        try {
          const { unreadCount } = await platform.evaluateSmartFolder(
            controller.signal,
            folder.id,
            false
          );
          next = { unreadCount, unavailable: false };
        } catch (error) {
          if (errorCode(error) === "smart-folder:missing-criteria")
            next = { unreadCount: 0, unavailable: true };
        }
        if (controller.signal.aborted) return;
        setStatus((current) => {
          const updated = new Map(current);
          if (next) updated.set(folder.id, next);
          else updated.delete(folder.id);
          return updated;
        });
      }
    })();
    return () => controller.abort();
  }, [indexing, platform, folders, revision]);

  const editSmartFolder = useCallback(
    async (edit: SmartFolderEdit) => {
      await platform.editSmartFolder(edit);
      await refresh().catch(pushError);
    },
    [platform, refresh, pushError]
  );

  const value = useMemo(
    () => ({
      folders: indexing ? folders : [],
      hasLoaded: indexing && hasLoaded,
      status,
      editing,
      setEditing,
      editSmartFolder,
    }),
    [indexing, folders, hasLoaded, status, editing, editSmartFolder]
  );
  return (
    <SmartFoldersContext.Provider value={value}>
      {children}
    </SmartFoldersContext.Provider>
  );
}
