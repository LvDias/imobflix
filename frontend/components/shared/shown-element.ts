export const isShown = (element: HTMLElement) => element.checkVisibility?.() ?? true;

// Next keeps the pages left behind in the document, hidden, with the same ids and their own h1.
export function shownElement(selector: string) {
  return [...document.querySelectorAll<HTMLElement>(selector)].find(isShown) ?? null;
}

export const shownTitle = () => shownElement("h1");
