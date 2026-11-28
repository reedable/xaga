import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { EmbeddingStartupState } from "../platform/Platform";
import { usePlatform } from "../platform/Platform";
import EmbeddingStartupContext from "./EmbeddingStartupContext";

export function EmbeddingStartupProvider({
  children,
}: {
  children: ReactNode;
}) {
  const platform = usePlatform();
  const [state, setState] = useState<EmbeddingStartupState>("loading");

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
            next === "loading" || next === "awaiting_library_choice";
          if (listening && !checking) return;
          if (
            next === "available" ||
            next === "unavailable" ||
            next.startsWith("invalid_")
          )
            return;
        } catch {
          if (!cancelled && beforeRead === revision) setState("unavailable");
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

  const value = useMemo(() => state, [state]);
  return (
    <EmbeddingStartupContext.Provider value={value}>
      {children}
    </EmbeddingStartupContext.Provider>
  );
}
