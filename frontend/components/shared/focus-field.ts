export function focusField(form: HTMLFormElement | null | undefined, name: string) {
  const control = form?.elements.namedItem(name);
  if (!(control instanceof HTMLElement)) return false;
  control.focus();
  return true;
}
