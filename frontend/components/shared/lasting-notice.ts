import { toast, type ExternalToast } from "sonner";
import { ApiError } from "@/lib/api/client";
import type { ArrivalNotice } from "@/lib/session";
import { isStale, maybeDone } from "./failure-text";
import { isUnconfirmed } from "./form-sheet";
import { inDoubt } from "./in-doubt";

export const lastingNotice = {
  duration: Infinity,
  action: { label: "Fechar", onClick: () => {} },
  classNames: { actionButton: "h-11! md:h-9!" },
};

// Two buttons beside the text would leave it a few letters wide on a phone: they go below it.
export const twoButtons = {
  actionButton: `${lastingNotice.classNames.actionButton} ml-0!`,
  cancelButton: lastingNotice.classNames.actionButton,
  toast: "flex-wrap!",
  content: "grow basis-[calc(100%-2rem)]!",
};

// Nobody knows whether it was done: it stays, for whoever already left the page. One per record, the newest.
const doubtId = (recordId: string) => `doubt-${recordId}`;
export function sayDoubt(recordId: string, text: string) {
  inDoubt.add(recordId);
  return toast.error(text, { ...lastingNotice, id: doubtId(recordId) });
}
// Another try had its answer.
export function dropDoubt(recordId: string) {
  inDoubt.delete(recordId);
  toast.dismiss(doubtId(recordId));
}
// After a try without an answer, a refusal because the data changed does not settle it: the first may have been done, and be
// what changed them. Also when the person closed the notice.
export const isStillInDoubt = (error: unknown, recordId: string) =>
  error instanceof Error && isStale(error) && inDoubt.has(recordId);

// For a write without a form. Returns whether it may have been done, and then says so. Only an answer about the record itself
// takes the doubt away. `hasName`: `what` says a name that somebody wrote, and leaves with the access.
export function saidDoubt(error: unknown, recordId: string, what: string, next: string, { hasName = false } = {}) {
  if (error instanceof Error && (isUnconfirmed(error) || isStillInDoubt(error, recordId))) {
    const notice = sayDoubt(recordId, maybeDone(error, what, next));
    if (hasName) leavesWithAccess(notice);
    return true;
  }
  if (error instanceof ApiError && [404, 409].includes(error.status)) dropDoubt(recordId);
  return false;
}

const withData = new Set<string | number>();

// For a notice with an amount, a name or an e-mail: it leaves the screen when the person loses a permission or changes role.
// Another account, the end of the session and a suspension open another document, which takes every notice.
export function leavesWithAccess(notice: string | number) {
  withData.add(notice);
}

export function dropNoticesWithData() {
  for (const notice of withData) toast.dismiss(notice);
  withData.clear();
}

// The button leaves the screen with its notice, and the library gives the focus back only when it is lost before that.
export function giveFocusBack() {
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
}

// The answer arrived on another page, where it would seem to be about the record on screen. It never says the name.
export function openRecordNotice(description: string, openRecord: () => void): ExternalToast {
  return {
    description,
    duration: Infinity,
    action: { label: "Abrir ficha", onClick: openRecord },
    cancel: lastingNotice.action,
    classNames: twoButtons,
  };
}

let last: { notice: ArrivalNotice; isShown: () => boolean } | undefined;

// Returns whether the notice is still on the screen.
export function showNotice(notice: ArrivalNotice) {
  const id = show(notice);
  // It may say who left with a broker. A warning stays: it is what says that a text was lost.
  if (typeof notice === "string" || "text" in notice) leavesWithAccess(id);
  const isShown = () => toast.getToasts().some((shown) => shown.id === id);
  last = { notice, isShown };
  return isShown;
}

// For a new document that the person did not ask for: it shows again what they may still be reading.
export const noticeOnScreen = () => (last?.isShown() ? last.notice : undefined);

function show(notice: ArrivalNotice) {
  if (typeof notice === "string") return toast.success(notice);
  if ("warning" in notice) return toast.warning(notice.warning, lastingNotice);
  const { label, href } = notice.link;
  return toast.success(notice.text, {
    duration: 10_000,
    action: { label, onClick: () => window.location.assign(href) },
    classNames: lastingNotice.classNames,
  });
}
