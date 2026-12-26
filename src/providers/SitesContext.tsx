import { createContext } from "react";
import type { Site } from "../types";

export type SitesContextType = {
  sites: Site[];
  hasLoaded?: boolean;
  favoriteSites?: Site[];
  /** The last read failed. `sites` holds the result of the read before it. */
  failed?: boolean;
  refreshSites: () => Promise<void>;
};

const SitesContext = createContext<SitesContextType | null>(null);

export default SitesContext;
