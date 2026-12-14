import { createContext, useContext } from "react";
import type { TabTarget } from "./tabs";

// Lets any screen open a terminal tab (the hub's "Open in Ezzio terminal").
export const TermContext = createContext<{ open: (t: TabTarget) => void; openSessions: string[] }>({ open: () => {}, openSessions: [] });
export const useTerm = () => useContext(TermContext);
