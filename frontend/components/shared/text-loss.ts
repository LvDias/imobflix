import { toast } from "sonner";
import { focusNext } from "./focus-next";
import { lastingNotice } from "./lasting-notice";
import { shownTitle } from "./shown-element";

const listeners = new Set<() => void>();

// A sheet that went away said, with the reason, that what was typed is gone. The page on the screen does not say it again.
export function textLossWasSaid() {
  for (const listener of listeners) listener();
}

export function onTextLossSaid(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}

// In a sheet of the page (SheetPage), or of any. What is being sent says by itself what came of it, and a sheet on its way
// out was closed by the person.
export function hasTypedInSheet(page?: string, { orSending = false } = {}) {
  const ofPage = page === undefined ? "" : `[data-page="${page}"]`;
  const footer = `[data-slot=form-sheet-footer]${ofPage}[data-dirty]${orSending ? "" : ":not([data-pending])"}`;
  return document.querySelector(`[role=dialog][data-state=open] ${footer}`) !== null;
}

export function sayTextIsLost() {
  toast.warning("O que você digitou não foi salvo.", lastingNotice);
  // After the sheets that left say where they leave the focus.
  setTimeout(() => focusNext(null, shownTitle()));
}
