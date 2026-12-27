import { useEffect, useState } from "react";
import { onArticleMoved, onTrashEmptied } from "../events/trash";
import { usePlatform } from "../platform/Platform";
import { useErrorSink } from "./useErrorSink";

export function useReadingHistory() {
  const platform = usePlatform();
  const { pushError } = useErrorSink();
  const [enabled, setEnabled] = useState(false);
  const [years, setYears] = useState<number[]>();

  useEffect(() => {
    let active = true;
    let revision = 0;
    let browsingEnabled = false;
    const refresh = () => {
      if (!active || !browsingEnabled) return;
      const request = ++revision;
      void platform
        .listHistoryYears()
        .then((value) => {
          if (active && request === revision) setYears(value);
        })
        .catch((error) => {
          if (active && request === revision) pushError(error);
        });
    };
    const changeEnabled = (value: boolean) => {
      if (!active) return;
      revision++;
      browsingEnabled = value;
      setEnabled(value);
      if (value) refresh();
      else setYears(undefined);
    };
    const onEnabled = platform.onReadingHistoryEnabled(changeEnabled);
    const onCleared = platform.onReadingHistoryCleared(() => {
      if (!active || !browsingEnabled) return;
      revision++;
      setYears([]);
    });
    const stopMoved = onArticleMoved(refresh);
    const stopEmptied = onTrashEmptied(refresh);
    void onEnabled
      .then(async () => {
        const current = revision;
        if (!active) return;
        const value = await platform.getReadingHistoryEnabled();
        if (active && current === revision) changeEnabled(value);
      })
      .catch((error) => {
        if (active) pushError(error);
      });
    return () => {
      active = false;
      stopMoved();
      stopEmptied();
      void onEnabled.then((dispose) => dispose()).catch(() => {});
      void onCleared.then((dispose) => dispose()).catch(() => {});
    };
  }, [platform, pushError]);

  return { enabled, years };
}
