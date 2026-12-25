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
