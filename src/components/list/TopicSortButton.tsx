import { Sort } from "@mui/icons-material";
import { Menu, MenuItem, Typography } from "@mui/material";
import { useId, useState } from "react";
import type { TopicSort } from "../../types";
import cx from "../../utils/cx";
import { IconButton } from "../controls/IconButton";
import dropdownCss from "../Dropdown.module.css";
import css from "./TopicSortButton.module.css";

type TopicSortButtonProps = {
  className?: string;
  value: TopicSort;
  onChange: (sort: TopicSort) => void;
  /** Why the relevance sort cannot be chosen; none when it can. */
  relevanceUnavailable?: string;
};

/** The ListView toolbar's sort button: a menu of the orders a Topic can use. It
 *  belongs in a ToolbarButtonGroup, which draws its fill. */
export default function TopicSortButton({
  className,
  value,
  onChange,
  relevanceUnavailable,
}: TopicSortButtonProps) {
  const id = useId();
  const menuId = `${id}-menu`;
  const reasonId = `${id}-reason`;
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const open = !!anchor;

  const itemProps = (sort: TopicSort) => ({
    role: "menuitemradio",
    "aria-checked": value === sort,
    "data-testid": `topic-sort-${sort}`,
    selected: value === sort,
    onClick: () => {
      setAnchor(null);
      onChange(sort);
    },
  });

  return (
    <>
      <IconButton
        title="Sort"
        aria-label="Sort"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        className={className}
        data-testid="topic-sort"
        size="large"
        onClick={(event) => setAnchor(event.currentTarget)}
      >
        <Sort fontSize="small" />
      </IconButton>
      <Menu
        id={menuId}
        className={cx(dropdownCss.Menu, dropdownCss.FitMenu)}
        anchorEl={anchor}
        open={open}
        transitionDuration={0}
        onClose={() => setAnchor(null)}
        slotProps={{
          // The keyboard reaches the disabled item, so a screen reader reads why.
          list: { "aria-label": "Sort", disabledItemsFocusable: true },
        }}
      >
        <MenuItem
          {...itemProps("similarity")}
          disabled={!!relevanceUnavailable}
          aria-describedby={relevanceUnavailable ? reasonId : undefined}
        >
          Most Relevant
        </MenuItem>
        {relevanceUnavailable && (
          <Typography
            id={reasonId}
            className={css.Reason}
            component="li"
            role="none"
            variant="caption"
          >
            {relevanceUnavailable}
          </Typography>
        )}
        <MenuItem {...itemProps("timestamp")}>Most Recent</MenuItem>
      </Menu>
    </>
  );
}
