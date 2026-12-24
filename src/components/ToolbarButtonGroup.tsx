import { Collapse, Fade } from "@mui/material";
import { Children, useState, type ReactNode } from "react";
import { useLayoutMotion } from "../hooks/useLayoutMotion";
import { ToolbarCapsule } from "./ToolbarControls";
import css from "./ToolbarControls.module.css";

/** Opens and closes a place in a toolbar row, so what is beside it slides aside
 *  instead of jumping. What it shows from the start appears at once. */
function Reveal({ show, children }: { show: boolean; children: ReactNode }) {
  const motion = useLayoutMotion();
  const [initiallyShown] = useState(show);
  const [changed, setChanged] = useState(false);
  if (!changed && show !== initiallyShown) setChanged(true);
  return (
    <Collapse
      {...motion}
      className={css.Reveal}
      orientation="horizontal"
      in={show}
      unmountOnExit
    >
      <Fade {...motion} appear={changed} in={show}>
        <div className={css.Revealed} inert={!show}>
          {children}
        </div>
      </Fade>
    </Collapse>
  );
}

/** One child's place in the group. It keeps the last button while it closes, and
 *  keeps still while the whole group closes around it. */
function Slot({ closing, button }: { closing: boolean; button: ReactNode }) {
  const [last, setLast] = useState(button);
  const [shown, setShown] = useState(!!button);
  if (button && button !== last) setLast(button);
  if (!closing && shown !== !!button) setShown(!!button);
  return <Reveal show={shown}>{button || last}</Reveal>;
}

/** The buttons that share one ToolbarCapsule. Give a button that comes and goes as
 *  a conditional child, `{condition && <IconButton />}`: the group grows and
 *  shrinks around it. With no buttons, or with `show` off, the group closes. All
 *  of it follows `useLayoutMotion`, so reduced motion makes each change at once. */
export function ToolbarButtonGroup({
  show = true,
  className,
  children,
}: {
  show?: boolean;
  className?: string;
  children: ReactNode;
}) {
  const open = show && Children.toArray(children).length > 0;
  return (
    <Reveal show={open}>
      <ToolbarCapsule className={className} data-toolbar-group>
        {Children.map(children, (button) => (
          <Slot closing={!open} button={button} />
        ))}
      </ToolbarCapsule>
    </Reveal>
  );
}
