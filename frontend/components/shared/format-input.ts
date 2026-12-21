export function formatInput(input: HTMLInputElement, format: (value: string) => string) {
  const formatted = format(input.value);
  if (formatted === input.value) return;
  const digitsBeforeCaret = input.value.slice(0, input.selectionStart ?? undefined).replace(/\D/g, "").length;
  input.value = formatted;
  let caret = 0;
  for (let seen = 0; seen < digitsBeforeCaret && caret < formatted.length; caret++) {
    if (/\d/.test(formatted[caret])) seen++;
  }
  input.setSelectionRange(caret, caret);
}
