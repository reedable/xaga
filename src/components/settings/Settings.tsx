import { ContrastIcon } from "../icons/ContrastIcon";
import { LockIcon } from "../icons/LockIcon";
import { useEffect } from "react";
import {
  Navigate,
  Route,
  Routes,
  useLocation,
  useNavigate,
} from "react-router-dom";
import { usePlatform } from "../../platform/Platform";
import { useWindowDrag } from "../../hooks/useWindowDrag";
import { ToolbarTabs } from "../controls/ToolbarTabs";
import { GearIcon } from "../icons/GearIcon";
import { HandIcon } from "../icons/HandIcon";
import { AppearanceSettings } from "./AppearanceSettings";
import { GeneralSettings } from "./GeneralSettings";
import { PrivacySettings } from "./PrivacySettings";
import css from "./Settings.module.css";

import { SettingsSaveProvider } from "./SettingsSaveProvider";
import { SecuritySettings } from "./SecuritySettings";
import { FetchSettingsProvider } from "./FetchSettingsProvider";

const PANES = [
  { id: "general", label: "General", Icon: GearIcon },
  { id: "appearance", label: "Appearance", Icon: ContrastIcon },
  { id: "privacy", label: "Privacy", Icon: HandIcon },
  { id: "security", label: "Security", Icon: LockIcon },
].map((pane) => ({ ...pane, testId: `settings-${pane.id}` }));

export function Settings() {
  const platform = usePlatform();
  const navigate = useNavigate();
  const location = useLocation();
  const drag = useWindowDrag();
  const pane = PANES.find(({ id }) => location.pathname.endsWith(`/${id}`));
  const title = pane?.label ?? "Settings";

  // The header draws the title; the native one names the window elsewhere, as
  // in the Window menu.
  useEffect(() => {
    // The platform logs a failure, and the header still shows the title.
    platform.setWindowTitle(title).catch(() => {});
  }, [platform, title]);

  return (
    <SettingsSaveProvider>
      <FetchSettingsProvider>
        <div className={css.Settings}>
          <header className={css.Header} {...drag}>
            <h1 className={css.Title}>{title}</h1>
            <ToolbarTabs
              label="Settings"
              tabs={PANES}
              selected={pane?.id}
              onSelect={(id) => navigate(`/${id}`)}
            />
          </header>

          <main className={css.Content}>
            <Routes>
              <Route index element={<Navigate to="general" replace />} />
              <Route path="general" element={<GeneralSettings />} />
              <Route path="appearance" element={<AppearanceSettings />} />
              <Route path="privacy" element={<PrivacySettings />} />
              <Route path="security" element={<SecuritySettings />} />
            </Routes>
          </main>
        </div>
      </FetchSettingsProvider>
    </SettingsSaveProvider>
  );
}
