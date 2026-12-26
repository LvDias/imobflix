import { toast } from "sonner";
import { lastingNotice } from "./lasting-notice";

// The sheets of this page (SheetPage) with something typed. One that is sending has its own notice of what came of it.
export const typedSheetsOf = (page: string) =>
  [...document.querySelectorAll("[data-slot=form-sheet-footer][data-dirty]:not([data-pending])")].filter(
    (footer) => footer.getAttribute("data-page") === page,
  );

let isSaying = false;
// Several pages may lose their text at once: one notice says it.
export function sayTextIsLost() {
  if (isSaying) return;
  isSaying = true;
  setTimeout(() => (isSaying = false));
  toast.warning("O que você digitou não foi salvo.", lastingNotice);
}
