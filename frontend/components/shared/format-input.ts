export function formatInput(input: HTMLInputElement, format: (value: string) => string, kept = /\d/) {
  const formatted = format(input.value);
  if (formatted === input.value) return;
  const beforeCaret = input.value.slice(0, input.selectionStart ?? undefined);
  const keptBeforeCaret = [...beforeCaret].filter((character) => kept.test(character)).length;
  input.value = formatted;
  let caret = 0;
  for (let seen = 0; seen < keptBeforeCaret && caret < formatted.length; caret++) {
    if (kept.test(formatted[caret])) seen++;
  }
  input.setSelectionRange(caret, caret);
}
