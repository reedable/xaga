import { useState } from "react";
import type { ArticleLoad } from "../../hooks/useArticleLoads";
import cx from "../../utils/cx";
import css from "./ArticleLoadProgress.module.css";

/**
 * The bar along the bottom inside the address bar. It fills over the Article load
 * timeout, so its width is an estimate, and assistive technology gets no value.
 */
export function ArticleLoadProgress({ load }: { load: ArticleLoad }) {
  return (
    <div className={css.Track}>
      <div
        role="progressbar"
        aria-label="Loading article"
        data-testid="article-load-progress"
        className={css.Bar}
      >
        {load.ended ? (
          <div className={cx(css.Fill, css.Full)} />
        ) : (
          load.timeoutMs !== undefined && (
            <TimedFill
              key={load.id}
              startedAt={load.startedAt}
              timeoutMs={load.timeoutMs}
            />
          )
        )}
      </div>
    </div>
  );
}

function TimedFill({
  startedAt,
  timeoutMs,
}: {
  startedAt: number;
  timeoutMs: number;
}) {
  // Fixed at mount: changing the delay of a running animation would move the bar.
  const [elapsed] = useState(() => performance.now() - startedAt);
  return (
    <div
      className={css.Fill}
      style={{
        animationDelay: `${-elapsed}ms`,
        animationDuration: `${timeoutMs}ms`,
      }}
    />
  );
}
