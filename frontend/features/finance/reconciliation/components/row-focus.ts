import { focusNext } from "@/components/shared/focus-next";
import type { HeadingRef } from "../../shared/components/record-sheet";

export const rowHeadingId = (entryId: string) => `conciliacao-${entryId}`;
const headingOf = (entryId: string) => document.getElementById(rowHeadingId(entryId));

export function focusAfterRow(entryId: string, following: string[], listHeading: HeadingRef) {
  setTimeout(() => {
    if (headingOf(entryId)) return;
    const next = following.map(headingOf).find((heading) => heading !== null);
    focusNext(null, next ?? listHeading.current);
  });
}

export function focusRow(entryId: string) {
  setTimeout(() => {
    focusNext(null, headingOf(entryId));
  });
}
