import { createContext, useContext } from "react";
import type { TabTarget } from "./tabs";

// Lets any screen open a terminal tab (the hub's "Open in Ezzio terminal").
type TermCtx = {
  open: (t: TabTarget) => void;
  openSessions: string[];
  newSession: () => void;
  openSettings: () => void;
  // Shows a session: its tab when open, else the Sessions screen.
  showSession: (id: string) => void;
  // The Sessions screen with only the sessions that used a skill.
  showSessionsOf: (skill: string, ids: string[]) => void;
  // The Files tab with one session's files.
  showFiles: (session: string) => void;
  // The Skills tab at one skill, in an account's folder.
  showSkill: (name: string, org: string | null) => void;
  addAccount: () => void;
  resumeAs: (sessionId: string, org: string) => void;
};
export const TermContext = createContext<TermCtx>({ open: () => {}, openSessions: [], newSession: () => {}, openSettings: () => {}, showSession: () => {}, showSessionsOf: () => {}, showSkill: () => {}, showFiles: () => {}, addAccount: () => {}, resumeAs: () => {} });
export const useTerm = () => useContext(TermContext);
