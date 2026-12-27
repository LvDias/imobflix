import { createContext, useContext } from "react";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type Entry = components["schemas"]["PlatformEntryDto"];
export type Answer<Data> = { data?: Data; error?: components["schemas"]["ErrorBody"]; response: Response };
/** Every request of the area goes through it: it knows when the session, the entry or the place in the team is over. */
export type Ask = <Data>(send: () => Promise<Answer<Data>>) => Promise<Data>;

export type ReasonKind = "refusal" | "suspension";
export type Draft = { userId: string; kind: ReasonKind; reason: string; message: string; reopens: boolean };
type Landing = { next?: string; isDue: boolean };

// `draft`: what is being written in a decision, which outlives the end of the entry. Only in memory.
// `landing`: the row that takes the focus after the decision of the one before it.
export const AreaContext = createContext<{
  ask: Ask;
  draft?: Draft;
  setDraft: (draft: Draft | undefined) => void;
  landing: Landing;
  setLanding: (landing: Landing) => void;
}>({
  ask: () => Promise.reject(new Error("Outside the area of the team")),
  setDraft: () => {},
  landing: { isDue: false },
  setLanding: () => {},
});

export const useArea = () => useContext(AreaContext);

export const entryRefusals = ["platform_entry_required", "two_factor_required"];

/** The area itself answers these, with another screen. */
export const isOfTheArea = (error: unknown) =>
  error instanceof ApiError &&
  (error.status === 401 || [...entryRefusals, "terms_outdated"].includes(error.detail?.code ?? ""));
