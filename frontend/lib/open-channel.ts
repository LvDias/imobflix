// A browser that blocks storage may refuse the channel too. Without it the other tabs learn of a change when the person
// comes back to them or when they send something.
export function openChannel(name: string) {
  if (typeof window === "undefined") return undefined;
  try {
    return new BroadcastChannel(name);
  } catch {
    return undefined;
  }
}
