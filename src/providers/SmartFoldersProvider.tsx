import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { onSavedStateChanged } from "../events/savedChanges";
import { useIndexStatus } from "./IndexStatusContext";
import { useEmbeddingStartupState } from "../hooks/useEmbeddingStartupState";
import { useErrorSink } from "../hooks/useErrorSink";
import { subscribe } from "../hooks/useEvents";
import { errorCode } from "../platform/errors";
import { usePlatform } from "../platform/Platform";
import type { SmartFolder, SmartFolderEdit } from "../smartFolders";
import { debounced } from "../utils/Decorator";
import {
  SmartFoldersContext,
  type SmartFoldersContextValue,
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
  const indexReady = useIndexStatus()?.state === "ready";
  const [folders, setFolders] = useState<SmartFolder[]>([]);
  const [hasLoaded, setHasLoaded] = useState(false);
  const [status, setStatus] = useState(new Map<string, SmartFolderStatus>());
  const [{ editing, onCreated }, setEditor] = useState<
    Pick<SmartFoldersContextValue, "editing" | "onCreated">
  >({ editing: undefined });
  const setEditing = useCallback<SmartFoldersContextValue["setEditing"]>(
    (editing, onCreated) => setEditor({ editing, onCreated }),
    []
  );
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
      subscribe(() => platform.onEmbeddingsChanged(recountLater)),
      onSavedStateChanged(platform, recountLater),
      // Retiring a Tag rewrites the folders that referenced it.
      subscribe(() =>
        platform.onTagsChanged(() => {
          void refresh().catch(pushError);
        })
      ),
    ];
    void platform
      .listSmartFolders(new AbortController().signal)
      .then((result) => {
        setFolders(result);
        setHasLoaded(true);
      }, pushError);
    return () => stops.forEach((stop) => stop());
  }, [indexing, platform, refresh, pushError]);

  // One folder at a time: each count reads the saved files and the index.
  useEffect(() => {
    if (!indexing || !indexReady) return;
    const controller = new AbortController();
    void (async () => {
      for (const folder of folders) {
        let next: SmartFolderStatus | undefined;
        try {
          const { entryCount, unreadCount, savedCount } =
            await platform.evaluateSmartFolder(
              controller.signal,
              folder.id,
              false
            );
          next = { entryCount, unreadCount, savedCount, unavailable: false };
        } catch (error) {
          if (errorCode(error) === "smart-folder:missing-criteria")
            next = {
              entryCount: 0,
              unreadCount: 0,
              savedCount: 0,
              unavailable: true,
            };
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
  }, [indexing, indexReady, platform, folders, revision]);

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
      onCreated,
      setEditing,
      editSmartFolder,
    }),
    [
      indexing,
      folders,
      hasLoaded,
      status,
      editing,
      onCreated,
      setEditing,
      editSmartFolder,
    ]
  );
  return (
    <SmartFoldersContext.Provider value={value}>
      {children}
    </SmartFoldersContext.Provider>
  );
}
