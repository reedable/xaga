import { useEffect, useState, type ReactNode } from "react";
import type { EmbeddingStartupStatus } from "../platform/Platform";
import { usePlatform } from "../platform/Platform";
import EmbeddingStartupContext, {
  EmbeddingStartupStatusContext,
} from "./EmbeddingStartupContext";

export function EmbeddingStartupProvider({
  children,
}: {
  children: ReactNode;
}) {
  const platform = usePlatform();
  const [state, setState] = useState<EmbeddingStartupStatus>({
    state: "loading",
  });

  useEffect(() => {
    let cancelled = false;

    let revision = 0;
    const unlisten = platform
      .onEmbeddingStartupChanged((next) => {
        revision += 1;
        if (!cancelled) setState(next);
      })
      .catch(() => undefined);

    async function readStartupState() {
      await unlisten;
      if (cancelled) return;
      const beforeRead = revision;
      try {
        const next = await platform.embeddingStartupState();
        if (!cancelled && beforeRead === revision) setState(next);
      } catch {
        if (!cancelled && beforeRead === revision)
          setState({ state: "unavailable" });
      }
    }

    void readStartupState();
    return () => {
      cancelled = true;
      void unlisten.then((dispose) => dispose?.());
    };
  }, [platform]);

  return (
    <EmbeddingStartupContext.Provider value={state.state}>
      <EmbeddingStartupStatusContext.Provider value={state}>
        {children}
      </EmbeddingStartupStatusContext.Provider>
    </EmbeddingStartupContext.Provider>
  );
}
