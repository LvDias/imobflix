import type { HeadingRef } from "../../shared/components/record-sheet";

export const rowHeadingId = (entryId: string) => `conciliacao-${entryId}`;
const headingOf = (entryId: string) => document.getElementById(rowHeadingId(entryId));

export function focusAfterRow(entryId: string, following: string[], listHeading: HeadingRef) {
  setTimeout(() => {
    if (document.activeElement !== document.body || headingOf(entryId)) return;
    const next = following.map(headingOf).find((heading) => heading !== null);
    (next ?? listHeading.current)?.focus();
  });
}

export function focusRow(entryId: string) {
  setTimeout(() => {
    if (document.activeElement === document.body) headingOf(entryId)?.focus();
  });
}
