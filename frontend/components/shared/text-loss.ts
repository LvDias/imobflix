import { toast } from "sonner";
import { focusNext } from "./focus-next";
import { lastingNotice } from "./lasting-notice";
import { isShown, shownTitle } from "./shown-element";

const refusedEvent = "sheet-refused";

// The form took a failure and shows it. Until React draws that, its sheet still looks like it is sending, and a page that
// closes it right then would leave the notice to the form, which is gone. So the sheet says it at once.
export function sheetWasRefused(footer: Element | null | undefined) {
  footer?.removeAttribute("data-pending");
  document.dispatchEvent(new Event(refusedEvent));
}

export function onSheetRefused(listener: () => void) {
  document.addEventListener(refusedEvent, listener);
  return () => document.removeEventListener(refusedEvent, listener);
}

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
export function hasTypedInSheet(page?: string, { orSending = false, onlyShown = false } = {}) {
  const ofPage = page === undefined ? "" : `[data-page="${page}"]`;
  const footer = `[data-slot=form-sheet-footer]${ofPage}[data-dirty]${orSending ? "" : ":not([data-pending])"}`;
  const typed = [...document.querySelectorAll<HTMLElement>(`[role=dialog][data-state=open] ${footer}`)];
  return typed.some((sheet) => !onlyShown || isShown(sheet));
}

export function sayTextIsLost() {
  toast.warning("O que você digitou não foi salvo.", lastingNotice);
  // After the sheets that left say where they leave the focus.
  setTimeout(() => focusNext(null, shownTitle()));
}
