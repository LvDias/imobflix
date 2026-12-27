import { z } from "zod";
import { formatMoney, invalidMoney, parseMoney } from "@/components/shared/money";
import { allTags, isListed, tagProblem, toTags, type Tags } from "@/components/shared/tags";
import type { PropertySearch } from "@/features/customers/shared/components/search-text";
import { isState, notAState } from "@/lib/states";

export type SearchValues = {
  // A radio button always has a value.
  purpose: "sale" | "rent" | "any";
  city: string;
  state: string;
  districts: Tags;
  categories: PropertySearch["categories"];
  bedrooms_from: string;
  price_from: string;
  price_to: string;
};

const money = (cents: number | null | undefined) => (cents ? formatMoney(cents) : "");

export const toSearchValues = (search: PropertySearch | undefined): SearchValues => ({
  purpose: search?.purpose ?? "any",
  city: search?.city ?? "",
  state: search?.state ?? "",
  districts: toTags(search?.districts ?? []),
  categories: search?.categories ?? [],
  bedrooms_from: search?.bedrooms_from ? String(search.bedrooms_from) : "",
  price_from: money(search?.price_from_cents),
  price_to: money(search?.price_to_cents),
});

export const toSearch = (values: SearchValues): PropertySearch => ({
  purpose: values.purpose === "any" ? null : values.purpose,
  city: values.city.trim() || null,
  state: values.state || null,
  districts: allTags(values.districts),
  categories: values.categories,
  bedrooms_from: Number(values.bedrooms_from) || null,
  price_from_cents: parseMoney(values.price_from) ?? null,
  price_to_cents: parseMoney(values.price_to) ?? null,
});

export const districtProblem = (tags: Tags) =>
  tags.draft.trim() && !isListed(tags) && tags.items.length >= 10 ? "Escolha até 10 bairros." : tagProblem(tags);

export const searchSchema = z.custom<SearchValues>().superRefine((values, context) => {
  const refuse = (field: keyof SearchValues, message: string) =>
    context.addIssue({ code: "custom", path: [field], message });
  const { city, districts, purpose, state } = values;
  const prices = (["price_from", "price_to"] as const).filter((field) => values[field].trim());
  if (prices.length && purpose === "any") refuse("purpose", "Escolha comprar ou alugar para usar o preço.");
  if (!city.trim() && allTags(districts).length) refuse("city", "Escolha a cidade dos bairros.");
  else if (!city.trim() && state) refuse("city", "Escolha a cidade.");
  if (state && !isState(state)) refuse("state", notAState);
  else if (city.trim() && !state) refuse("state", "Escolha o estado da cidade.");
  const tooMany = districtProblem(districts);
  if (tooMany) refuse("districts", tooMany);
  const wrong = prices.filter((field) => !parseMoney(values[field]));
  for (const field of wrong) refuse(field, invalidMoney);
  if (prices.length === 2 && !wrong.length && parseMoney(values.price_to)! < parseMoney(values.price_from)!) {
    refuse("price_to", "O preço final deve ser igual ou maior que o inicial.");
  }
});
