const outside = "script, style, template, next-route-announcer, [aria-live]";
const question = "[role=alertdialog], [data-slot=alert-dialog-overlay]";
const media = "img, video, iframe, object, embed";

// Nothing typed in it, and it could not be closed: it would only cover the text of the page.
const isUntouchedSheet = (node: Element | null) => !!node?.matches("[role=dialog]") && !node.querySelector("[data-dirty]");

const withDescendants = (nodes: Element[]) => nodes.flatMap((node) => [node, ...node.querySelectorAll("*")]);

function freeze(original: Element, copy: Element) {
  if (original instanceof HTMLInputElement && copy instanceof HTMLInputElement) {
    if (original.type === "file") {
      copy.disabled = true;
      return;
    }
    // The type of a password is text while the person shows it, and the HTML has the value too.
    // `data-not-kept`: a code, or a field that takes the CPF or the WhatsApp of a customer only to search.
    const isDropped = original.matches("[data-password], [data-not-kept]");
    if (isDropped) copy.removeAttribute("value");
    copy.value = isDropped ? "" : original.value;
    copy.checked = original.checked;
    copy.readOnly = true;
    // Only a text can be read only: a choice would still change with a tap.
    if (["radio", "checkbox"].includes(original.type)) copy.disabled = true;
  } else if (original instanceof HTMLTextAreaElement && copy instanceof HTMLTextAreaElement) {
    copy.value = original.value;
    copy.readOnly = true;
  } else if (original instanceof HTMLSelectElement && copy instanceof HTMLSelectElement) {
    copy.selectedIndex = original.selectedIndex;
  } else if (copy instanceof HTMLButtonElement) copy.disabled = true;
  copy.removeAttribute("href");
  // A closed part of a form, with what was typed in it. Its button does nothing in the copy.
  if (original.hasAttribute("data-kept-hidden")) copy.removeAttribute("hidden");
  // Of the closed rows of a record, only the one with text typed in it opens.
  if (original.hasAttribute("data-row-content") && original.querySelector("[data-typed], [data-sending]")) copy.removeAttribute("hidden");
  // Hidden and out of reach of the mouse only by the question that was open over it.
  if (original.hasAttribute("data-aria-hidden")) copy.removeAttribute("aria-hidden");
  // The sheet was leaving, and in the copy it stays: what was typed in it can still be copied.
  if (original.matches("[role=dialog] > [inert]")) copy.removeAttribute("inert");
  if (copy instanceof HTMLElement) copy.style.pointerEvents = "";
}

// A still copy of the screen: no code, request, preview or revealed document is left, and the typed text can be copied.
export function freezePage() {
  const parts = [...document.body.children].filter(
    (node) =>
      !node.matches(`${outside}, ${question}`) &&
      !isUntouchedSheet(node) &&
      !(node.matches("[data-slot=sheet-overlay]") && isUntouchedSheet(node.nextElementSibling)),
  );
  const copies = parts.map((node) => node.cloneNode(true) as Element);
  const originals = withDescendants(parts);
  const nodes = withDescendants(copies);
  const scrolled = originals.flatMap((node, index) => (node.scrollTop > 0 ? [[nodes[index], node.scrollTop] as const] : []));
  const focused = nodes[originals.indexOf(document.activeElement as Element)];
  const pageTop = window.scrollY;

  originals.forEach((original, index) => freeze(original, nodes[index]));
  const isSheet = (node: Element) => node.matches("[role=dialog], [data-slot=sheet-overlay]");
  if (copies.some(isSheet)) for (const copy of copies) copy.toggleAttribute("inert", !isSheet(copy));
  for (const node of nodes) {
    if (node.matches(`${media}, [data-not-copied]`)) node.remove();
    else if (node.matches("[data-revealed]")) node.textContent = "••••••";
  }
  return {
    copies,
    restore() {
      for (const [node, top] of scrolled) node.scrollTop = top;
      window.scrollTo(0, pageTop);
      if (focused instanceof HTMLElement) focused.focus({ preventScroll: true });
    },
  };
}
