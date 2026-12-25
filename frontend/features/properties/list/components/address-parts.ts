import { createParser } from "nuqs";
import { staysOutOfAddress } from "@/components/shared/private-search";
import type { usePlaces } from "../../shared/api/use-properties";

export type City = { state: string; city: string };

// Two states can have a city with the same name.
export const parseAsCity = createParser<City>({
  parse: (value) => {
    const [, city, state] = /^(.+)-([A-Z]{2})$/.exec(value) ?? [];
    return city && state ? { city, state } : null;
  },
  serialize: ({ city, state }) => `${city}-${state}`,
  eq: (one, other) => one.city === other.city && one.state === other.state,
});
export const cityValue = parseAsCity.serialize;

export const parseAsSearch = createParser({
  parse: (value) => (staysOutOfAddress(value) ? null : value),
  serialize: String,
}).withDefault("");
export const parseAsText = createParser({ parse: (value) => value || null, serialize: String });

export const parseAsId = createParser({
  parse: (value) => (/^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i.test(value) ? value : null),
  serialize: String,
});

// In place of the id of a captor.
export const nobody = "ninguem";
export const parseAsCaptor = createParser({
  parse: (value) => (value === nobody ? value : parseAsId.parse(value)),
  serialize: String,
});

type Place = { cidade: City | null; bairro: string | null };

// A place that the account does not have, or no longer has, filters nothing.
export function knownPlace(places: ReturnType<typeof usePlaces>["data"], { cidade, bairro }: Place): Place {
  const place = places?.find(({ city, state }) => cidade?.city === city && cidade.state === state);
  if (!cidade || (places && !place)) return { cidade: null, bairro: null };
  return { cidade, bairro: place && bairro && !place.districts.includes(bairro) ? null : bairro };
}

export function validRange({ de, ate }: { de: number | null; ate: number | null }) {
  const [first, last] = [de, ate].map((cents) => (cents !== null && cents >= 0 ? cents : null));
  return { de: first, ate: last !== null && first !== null && last < first ? null : last };
}

export const validBedrooms = (count: number | null) => (count && count >= 1 && count <= 5 ? count : null);
