export const cardId = (requestId: string) => `pedido-${requestId}`;

// The next one that waits for an answer, or the first one before it. To be asked before the answer takes the card away.
export function nextWaiting(card: Element | null) {
  const cards = [...(card?.parentElement?.querySelectorAll<HTMLElement>(":scope > li") ?? [])];
  const others = cards.filter((one) => one !== card && one.hasAttribute("data-waiting"));
  const place = cards.findIndex((one) => one === card);
  const next = others.find((one) => cards.indexOf(one) > place) ?? others[0];
  return () => (next?.isConnected ? next : null);
}
