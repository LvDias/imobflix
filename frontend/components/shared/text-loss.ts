const listeners = new Set<() => void>();

// A sheet that went away said, with the reason, that what was typed is gone. The page on the screen does not say it again.
export function textLossWasSaid() {
  for (const listener of listeners) listener();
}

export function onTextLossSaid(listener: () => void) {
  listeners.add(listener);
  return () => void listeners.delete(listener);
}
