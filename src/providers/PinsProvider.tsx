import { onArticleMoved, onTrashEmptied } from "../events/trash";
import { subscribe } from "../hooks/useEvents";
import { useEmbeddingStartupState } from "../hooks/useEmbeddingStartupState";
import {
  useEffect,
  useState,
  useCallback,
  useMemo,
  useRef,
  type ReactNode,
} from "react";
import { usePlatform } from "../platform/Platform";
import { useErrorSink } from "../hooks/useErrorSink";
import {
  pinTargets,
  type PinTarget,
  type PinNode,
  type PinEdit,
  type PinPlacement,
} from "../pins";
import { PinsContext } from "./PinsContext";

export default function PinsProvider({ children }: { children: ReactNode }) {
  const platform = usePlatform();
  const indexing = useEmbeddingStartupState() !== "disabled";
  const { pushError } = useErrorSink();
  const [tree, setPins] = useState<PinNode[]>([]);
  const pins = useMemo(
    () => (indexing ? pinTargets(tree) : []),
    [indexing, tree]
  );
  const requests = useRef({ generation: 0, active: false });
  const controller = useRef(new AbortController());
  const refresh = useCallback(async () => {
    const request = ++requests.current.generation;
    const result = await platform.listPins(controller.current.signal);
    if (requests.current.active && request === requests.current.generation)
      setPins(result);
  }, [platform]);
  useEffect(() => {
    if (!indexing) return;
    const state = requests.current;
    state.active = true;
    let active = true;
    let stop: (() => void) | undefined;
    void (async () => {
      stop = await platform.onPinChanged(() => {
        if (active) void refresh().catch(pushError);
      });
      if (!active) {
        stop();
        return;
      }
      await refresh();
    })().catch((error) => {
      if (active) pushError(error);
    });
    // A tag merge replaces its pins as its last step, before the merge retires.
    const stopTags = subscribe(() =>
      platform.onTagsChanged(() => {
        if (active) void refresh().catch(pushError);
      })
    );
    const stopTrash = onArticleMoved(() => void refresh().catch(pushError));
    const stopEmpty = onTrashEmptied(() => void refresh().catch(pushError));
    return () => {
      active = false;
      state.active = false;
      ++state.generation;
      stop?.();
      stopTags();
      stopTrash();
      stopEmpty();
    };
  }, [indexing, platform, refresh, pushError]);
  const setPin = useCallback(
    async (target: PinTarget, pinned: boolean, placement?: PinPlacement) => {
      // Removing a Smart Folder shortcut removes the folder with it.
      if (target.type === "smart-folder" && !pinned)
        await platform.editSmartFolder({ action: "delete", id: target.id });
      else if (placement) await platform.setPin(target, pinned, placement);
      else await platform.setPin(target, pinned);
      await refresh().catch(pushError);
    },
    [platform, refresh, pushError]
  );
  const organizePins = useCallback(
    async (edit: PinEdit) => {
      await platform.organizePins(edit);
      await refresh();
    },
    [platform, refresh]
  );
  const value = useMemo(
    () => ({
      pins,
      tree: indexing ? tree : [],
      setPin,
      organizePins,
      refreshPins: refresh,
    }),
    [indexing, pins, tree, setPin, organizePins, refresh]
  );
  return <PinsContext.Provider value={value}>{children}</PinsContext.Provider>;
}
