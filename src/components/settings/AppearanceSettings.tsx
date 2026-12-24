import { DensityLarge, DensitySmall } from "@mui/icons-material";
import { MenuItem, Typography } from "@mui/material";
import { IconButton } from "../controls/IconButton";
import { LargerTextIcon, SmallerTextIcon } from "../icons/TextSizeIcons";
import {
  SettingsGroup,
  SettingsRow,
  SettingsSwitch,
} from "../controls/SettingsGroup";
import { useId, type ReactNode } from "react";
import { useAppearance } from "../../hooks/useAppearance";
import {
  HTML_READER_FONT_SIZE_MAX,
  HTML_READER_FONT_SIZE_MIN,
  HTML_READER_LINE_HEIGHT_MAX,
  HTML_READER_LINE_HEIGHT_MIN,
  HTML_READER_LINE_HEIGHT_STEP,
  type ThemeSetting,
} from "../../providers/AppearanceContext";
import type { FontFamily } from "../../utils/FontFamily";
import Dropdown from "../Dropdown";
import css from "./AppearanceSettings.module.css";

interface StepperProps {
  value: number;
  display: string;
  min: number;
  max: number;
  step: number;
  decrementIcon: ReactNode;
  incrementIcon: ReactNode;
  decrementLabel: string;
  incrementLabel: string;
  onChange: (value: number) => void;
}

function Stepper({
  value,
  display,
  min,
  max,
  step,
  decrementIcon,
  incrementIcon,
  decrementLabel,
  incrementLabel,
  onChange,
}: StepperProps) {
  return (
    <div className={css.Stepper}>
      <IconButton
        title={decrementLabel}
        size="small"
        disabled={value <= min}
        onClick={() => onChange(Math.round((value - step) * 10) / 10)}
        aria-label={decrementLabel}
      >
        {decrementIcon}
      </IconButton>

      <Typography variant="body2" className={css.StepperLabel}>
        {display}
      </Typography>

      <IconButton
        title={incrementLabel}
        size="small"
        disabled={value >= max}
        onClick={() => onChange(Math.round((value + step) * 10) / 10)}
        aria-label={incrementLabel}
      >
        {incrementIcon}
      </IconButton>
    </div>
  );
}

export function AppearanceSettings() {
  const {
    themeSetting,
    changeTheme,
    xagaColors,
    setXagaColors,
    htmlReaderView: view,
    changeHtmlReaderView,
    htmlReaderFontFamily,
    setHtmlReaderFontFamily,
    htmlReaderFontSize,
    setHtmlReaderFontSize,
    htmlReaderLineHeight,
    setHtmlReaderLineHeight,
  } = useAppearance();
  const id = useId();

  return (
    <div>
      <SettingsGroup>
        <SettingsRow label="Theme" labelId={`${id}-theme`}>
          <Dropdown
            inline
            fitMenu
            labelId={`${id}-theme`}
            value={themeSetting}
            onChange={(e) => changeTheme(e.target.value as ThemeSetting)}
          >
            <MenuItem value="auto">Auto (System)</MenuItem>
            <MenuItem value="dark">Dark</MenuItem>
            <MenuItem value="light">Light</MenuItem>
          </Dropdown>
        </SettingsRow>
        <SettingsSwitch
          name="xaga-colors"
          label="Improve color contrast"
          description="Xaga uses the macOS colors and adjusts those that are hard to read. Turn this off to use the macOS colors unchanged."
          checked={xagaColors}
          onChange={setXagaColors}
        />
      </SettingsGroup>

      <SettingsGroup title="Reading" titleTestId="reading-settings">
        <SettingsRow label="Default article view" labelId={`${id}-view`}>
          <Dropdown
            inline
            fitMenu
            data-testid="article-view"
            labelId={`${id}-view`}
            value={view}
            onChange={(e) =>
              changeHtmlReaderView(e.target.value as typeof view)
            }
          >
            <MenuItem value="summary">Summary</MenuItem>
            <MenuItem value="reader">Reader</MenuItem>
          </Dropdown>
        </SettingsRow>
        <SettingsRow label="Font" labelId={`${id}-font`}>
          <Dropdown
            inline
            fitMenu
            labelId={`${id}-font`}
            value={htmlReaderFontFamily}
            onChange={(e) =>
              setHtmlReaderFontFamily(e.target.value as FontFamily)
            }
          >
            <MenuItem value="system">System UI</MenuItem>
            <MenuItem value="serif">Serif</MenuItem>
            <MenuItem value="sans-serif">Sans-serif</MenuItem>
            <MenuItem value="monospace">Monospace</MenuItem>
          </Dropdown>
        </SettingsRow>
        <SettingsRow label="Font size">
          <Stepper
            value={htmlReaderFontSize}
            display={`${htmlReaderFontSize}px`}
            min={HTML_READER_FONT_SIZE_MIN}
            max={HTML_READER_FONT_SIZE_MAX}
            step={1}
            decrementIcon={<SmallerTextIcon small />}
            incrementIcon={<LargerTextIcon small />}
            decrementLabel="Decrease font size"
            incrementLabel="Increase font size"
            onChange={setHtmlReaderFontSize}
          />
        </SettingsRow>
        <SettingsRow label="Line height">
          <Stepper
            value={htmlReaderLineHeight}
            display={htmlReaderLineHeight.toFixed(1)}
            min={HTML_READER_LINE_HEIGHT_MIN}
            max={HTML_READER_LINE_HEIGHT_MAX}
            step={HTML_READER_LINE_HEIGHT_STEP}
            decrementIcon={<DensitySmall fontSize="small" />}
            incrementIcon={<DensityLarge fontSize="small" />}
            decrementLabel="Tighten line height"
            incrementLabel="Loosen line height"
            onChange={setHtmlReaderLineHeight}
          />
        </SettingsRow>
      </SettingsGroup>
    </div>
  );
}
