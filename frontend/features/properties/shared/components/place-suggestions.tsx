"use client";

import { useId } from "react";
import type { usePlaces } from "../api/use-properties";

const sameText = (one: string, other: string) => one.trim().localeCompare(other.trim(), "pt-BR", { sensitivity: "base" }) === 0;

// Cities and neighborhoods the account already wrote, so that each one is written in one way. The fields take any text.
export function usePlaceSuggestions(
  places: ReturnType<typeof usePlaces>["data"] = [],
  state: string,
  city: string,
) {
  const id = useId();
  const inState = places.filter((place) => !state || place.state === state);
  const cities = [...new Set(inState.map((place) => place.city))];
  const districts = [...new Set(inState.filter((place) => sameText(place.city, city)).flatMap((place) => place.districts))];
  const ids = { city: `${id}-cidades`, district: `${id}-bairros` };
  return {
    suggestions: ids,
    lists: (
      <>
        <Options id={ids.city} values={cities} />
        <Options id={ids.district} values={districts} />
      </>
    ),
  };
}

function Options({ id, values }: { id: string; values: string[] }) {
  return (
    <datalist id={id}>
      {values.map((value) => (
        <option key={value} value={value} />
      ))}
    </datalist>
  );
}
