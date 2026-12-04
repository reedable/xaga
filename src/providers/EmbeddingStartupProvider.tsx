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
      const listening = !!(await unlisten);
      while (!cancelled) {
        const beforeRead = revision;
        try {
          const next = await platform.embeddingStartupState();
          if (cancelled) return;
          if (beforeRead !== revision) return;
          setState(next);
          const checking =
            next.state === "loading" ||
            next.state === "awaiting_library_choice";
          if (listening && !checking) return;
          if (
            next.state === "available" ||
            next.state === "disabled" ||
            next.state === "unavailable" ||
            next.state.startsWith("invalid_")
          )
            return;
        } catch {
          if (!cancelled && beforeRead === revision)
            setState({ state: "unavailable" });
          return;
        }
        await new Promise((resolve) => setTimeout(resolve, 100));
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
