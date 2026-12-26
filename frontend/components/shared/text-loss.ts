import { toast } from "sonner";
import { focusNext } from "./focus-next";
import { lastingNotice } from "./lasting-notice";
import { isShown, shownTitle } from "./shown-element";

const refusedEvent = "sheet-refused";
// The one already marked does not change with a click.
const choice = "[role=radio][aria-checked=false], [role=checkbox]";

// The form took a failure and shows it. Until React draws that, its sheet still looks like it is sending, and a page that
// closes it right then would leave the notice to the form, which is gone. So the sheet says it at once. A form outside a
// sheet does the same. `unconfirmed`: what to say of a sending without an answer, which may have been saved. It holds until
// something is saved: a refusal of the next try says nothing of the first one, and may even come from it.
export function sheetWasRefused(sent: Element | null | undefined, unconfirmed?: string) {
  sent?.removeAttribute("data-pending");
  sent?.removeAttribute("data-sending");
  if (sent && unconfirmed) {
    if (!sent.hasAttribute("data-unconfirmed")) {
      const typedAfter = () => sent.setAttribute("data-typed-after", "");
      const place = sent.closest("[role=dialog]") ?? sent;
      place.addEventListener("input", typedAfter);
      // The choices are buttons, which have no event of their own when they change.
      place.addEventListener("click", ({ target }) => {
        if (target instanceof Element && target.closest(choice)) typedAfter();
      });
    }
    sent.setAttribute("data-unconfirmed", unconfirmed);
    sent.removeAttribute("data-typed-after");
  }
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

const lostPages = new Set<(page: string) => void>();

// The sheets of a page that came back without what was typed close: their forms were made again, with what is saved.
export function closeLostSheets(page: string) {
  for (const listener of lostPages) listener(page);
}

export function onSheetsLost(listener: (page: string) => void) {
  lostPages.add(listener);
  return () => void lostPages.delete(listener);
}

export const textLost = "O que você digitou não foi salvo.";

export const mayBeSaved = (name: string, check = "Confira antes de repetir.") =>
  `O envio de “${name}” pode ter sido salvo. ${check}`;

// What to say of the footers and forms that go away with what was typed: of each sending without an answer, and of the text
// that was surely not sent. `hasMore`: there was text out of them too.
export function lossOf(typed: (Element | undefined)[], hasMore = false) {
  const lost = typed.filter((element) => element !== undefined);
  const sent = new Set(lost.flatMap((element) => element.getAttribute("data-unconfirmed") ?? []));
  const isMore = hasMore || lost.some((element) => !element.matches("[data-unconfirmed]:not([data-typed-after])"));
  if (sent.size === 0) return isMore ? textLost : undefined;
  return [...sent, ...(isMore ? ["O que você digitou depois não foi salvo."] : [])].join(" ");
}

// The sheets of the page (SheetPage), or of any, with something typed. What is being sent says by itself what came of it, and a
// sheet on its way out was closed by the person.
export function typedSheets(page?: string, { orSending = false, onlyShown = false } = {}) {
  const ofPage = page === undefined ? "" : `[data-page="${page}"]`;
  const footer = `[data-slot=form-sheet-footer]${ofPage}[data-dirty]${orSending ? "" : ":not([data-pending])"}`;
  const typed = [...document.querySelectorAll<HTMLElement>(`[role=dialog][data-state=open] ${footer}`)];
  return typed.filter((sheet) => !onlyShown || isShown(sheet));
}

export const lossInSheets = (...which: Parameters<typeof typedSheets>) => lossOf(typedSheets(...which));

export function sayTextIsLost(loss: string) {
  toast.warning(loss, lastingNotice);
  textLossWasSaid();
  // After the sheets that left say where they leave the focus.
  setTimeout(() => focusNext(null, shownTitle()));
}
