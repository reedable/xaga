import { createContext } from "react";

export const SidebarListLayoutContext = createContext<{
  compact: boolean;
} | null>(null);
