import { citiesOfStates } from "./cities-list";
import { lettersOf, states } from "./states";

// The list is big: import this file only with `import()`, when the person enters the field.

/** `state` is the code, as "GO". */
export type City = { name: string; state: string };

const capitals = new Set(states.map(({ code, capital }) => `${capital}-${code}`));
const all = Object.entries(citiesOfStates)
  .flatMap(([state, names]) => names.split("|").map((name) => ({ city: { name, state }, letters: lettersOf(name), isCapital: capitals.has(`${name}-${state}`) })))
  .sort((one, other) => (one.letters < other.letters ? -1 : one.letters > other.letters ? 1 : 0));

/** The ones with this whole name, in the state or in every one that has it. */
export function citiesNamed(name: string, state?: string): City[] {
  const letters = lettersOf(name);
  return all.filter((one) => one.letters === letters && (!state || one.city.state === state)).map(({ city }) => city);
}

/** The same name first, then the ones that start so, with the capitals before, then the ones that have it. Nothing typed: the first of the state. */
export function findCities(typed: string, state?: string, most = 20): City[] {
  const letters = lettersOf(typed);
  if (!letters && !state) return [];
  const groups: City[][] = [[], [], [], []];
  for (const { city, letters: name, isCapital } of all) {
    if (state && city.state !== state) continue;
    const place = name.indexOf(letters);
    if (place >= 0) groups[name === letters ? 0 : place > 0 ? 3 : isCapital ? 1 : 2].push(city);
  }
  return groups.flat().slice(0, most);
}
