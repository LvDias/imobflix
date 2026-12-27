"use client";

import { useState } from "react";
import { TagField } from "@/components/shared/tag-field";
import type { City } from "@/lib/cities";
import { neededToPublish } from "./steps";

type Props = Omit<React.ComponentProps<typeof TagField>, "label" | "help" | "suggestions" | "format" | "onFocus">;

// The profile keeps only the name, so the cities with the same one are one suggestion, with all their states.
function byName(found: City[]) {
  const states = new Map<string, string[]>();
  for (const { name, state } of found) states.set(name, [...(states.get(name) ?? []), state]);
  return [...states].map(([name, codes]) => ({ key: name, name, about: codes.join(", ") }));
}

/** It helps and never holds: a city that is not in the list is added as it was written. */
export function CitiesField({ value, onChange, onBlur, ...props }: Props) {
  const [cities, setCities] = useState<typeof import("@/lib/cities")>();
  // "goiania" is written as in the list. "Iporã" and "Iporá" are two cities: who wrote one of them whole meant it.
  function asListed(text: string) {
    const named = cities?.citiesNamed(text) ?? [];
    return named.some(({ name }) => name === text.trim()) ? text : (named[0]?.name ?? text);
  }

  return (
    <TagField
      {...props}
      label="Cidades"
      help={`${neededToPublish} Se a cidade não estiver na lista, toque em Adicionar.`}
      value={value}
      onChange={onChange}
      format={asListed}
      suggestions={cities ? byName(cities.findCities(value.draft)) : []}
      // The list is big, and comes only to who uses the field. Without it, this is a text field.
      onFocus={() => void import("@/lib/cities").then(setCities, () => {})}
      onBlur={() => {
        onBlur();
        // What was typed and not added is saved too.
        const draft = asListed(value.draft);
        if (draft !== value.draft) onChange({ ...value, draft });
      }}
    />
  );
}
