import { leavingWith, type Card } from "./catalog";

/** The ceilings of the server. */
export const maxPanels = 10;
export const longestName = 60;

export const oneLine = (text: string) => text.replace(/\s+/g, " ").trim();

/** The name, with a number when another panel already has it. Characters are counted as the server does. */
export function freeName(name: string, taken: string[]) {
  for (let turn = 1; ; turn++) {
    const suffix = turn === 1 ? "" : ` ${turn}`;
    const free = [...name].slice(0, longestName - suffix.length).join("").trim() + suffix;
    if (!taken.includes(free)) return free;
  }
}

/** Without what the server would refuse: a card of a newer version, and the formulas that calculate with it. */
export function copyOf(cards: Card[]) {
  const left = cards.filter(({ kind }) => kind === "unknown").flatMap(({ id }) => leavingWith(cards, id));
  return cards.filter((card) => !left.includes(card));
}

type Person = { id: string; workspace?: { id: string } | null };
const firstKey = ({ id, workspace }: Person) => `dashboards:first:${workspace?.id}:${id}`;

// shortcut: only in this browser, until the server has a field for it, which takes a migration.
export function firstOf(person: Person) {
  try {
    return localStorage.getItem(firstKey(person));
  } catch {
    return null;
  }
}

/** False when the browser keeps nothing: blocked by the person, or full. */
export function rememberFirst(person: Person, id: string) {
  try {
    localStorage.setItem(firstKey(person), id);
    return true;
  } catch {
    return false;
  }
}
