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
  const cities = places.map((place) => ({ name: place.city, state: place.state }));
  const districts = [...new Set(inState.filter((place) => sameText(place.city, city)).flatMap((place) => place.districts))];
  return {
    suggestions: { city: cities, district: id },
    lists: (
      <datalist id={id}>
        {districts.map((district) => (
          <option key={district} value={district} />
        ))}
      </datalist>
    ),
  };
}
