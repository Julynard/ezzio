import { createContext, useContext } from "react";
import type { TabTarget } from "./tabs";

// Lets any screen open a terminal tab (the hub's "Open in Ezzio terminal").
type TermCtx = {
  open: (t: TabTarget) => void;
  openSessions: string[];
  addAccount: () => void;
  resumeAs: (sessionId: string, org: string) => void;
};
export const TermContext = createContext<TermCtx>({ open: () => {}, openSessions: [], addAccount: () => {}, resumeAs: () => {} });
export const useTerm = () => useContext(TermContext);
