import { Close } from "@mui/icons-material";
import { InputBase, Paper, Typography } from "@mui/material";
import { IconButton } from "../controls/IconButton";
import { LeftChevron, RightChevron } from "../icons/Chevrons";
import { useEffect, useRef } from "react";
import cx from "../../utils/cx";
import { LITERAL_INPUT } from "../../utils/literalInput";
import css from "./FindBar.module.css";

interface FindBarProps {
  query: string;
  current: number;
  total: number;
  onChange: (query: string) => void;
  onNavigate: (direction: 1 | -1) => void;
  onClose: () => void;
}

export function FindBar({
  query,
  current,
  total,
  onChange,
  onNavigate,
  onClose,
}: FindBarProps) {
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    inputRef.current?.focus();
    inputRef.current?.select();
  }, []);

  function handleKeyDown(e: React.KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      onClose();
    } else if (e.key === "Enter") {
      e.preventDefault();
      onNavigate(e.shiftKey ? -1 : 1);
    }
  }

  const noResults = query.length > 0 && total === 0;

  return (
    <Paper elevation={4} className={css.FindBar}>
      <InputBase
        inputRef={inputRef}
        value={query}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={handleKeyDown}
        placeholder="Find in article…"
        inputProps={{
          ...LITERAL_INPUT,
          "aria-label": "Find in article",
          name: "article-find",
        }}
        className={cx(css.Input, noResults && css.InputNoResults)}
      />

      <Typography
        variant="caption"
        color={noResults ? "error" : "text.secondary"}
        className={css.Count}
      >
        {noResults ? "No results" : total > 0 ? `${current} / ${total}` : ""}
      </Typography>

      <IconButton
        title="Previous match"
        size="small"
        onClick={() => onNavigate(-1)}
        disabled={total === 0}
        aria-label="Previous match"
      >
        <LeftChevron small />
      </IconButton>

      <IconButton
        title="Next match"
        size="small"
        onClick={() => onNavigate(1)}
        disabled={total === 0}
        aria-label="Next match"
      >
        <RightChevron small />
      </IconButton>

      <IconButton
        title="Close find bar"
        size="small"
        onClick={onClose}
        aria-label="Close find bar"
      >
        <Close fontSize="inherit" />
      </IconButton>
    </Paper>
  );
}
