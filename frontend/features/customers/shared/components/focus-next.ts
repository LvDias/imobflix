export function focusNext(row: HTMLElement, target: HTMLElement | null) {
  const { activeElement } = document;
  if (activeElement === document.body || row.contains(activeElement)) target?.focus();
}

export function rowAfter(row: HTMLElement) {
  const next = row.nextElementSibling;
  return next instanceof HTMLElement ? next : null;
}
