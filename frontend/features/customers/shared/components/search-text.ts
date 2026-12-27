import { categoryLabels } from "@/components/shared/property-text";
import type { components } from "@/lib/api/schema";
import { reais } from "./history-text";

type Schemas = components["schemas"];

export type PropertySearch = Schemas["PropertySearchDto"];
type Offer = Pick<Schemas["MatchingPropertyDto"], "bedrooms" | "category" | "city" | "district">;

const hasPrice = ({ price_from_cents: from, price_to_cents: to }: PropertySearch) => Boolean(from || to);

// The rule of `is_filled` in backend/crates/customers/src/enterprise/entities/property_search.rs. Change both together.
export const canMatch = (search: PropertySearch) =>
  Boolean(search.city || search.districts.length || search.categories.length || search.bedrooms_from || hasPrice(search));

export function priceText({ price_from_cents: from, price_to_cents: to, purpose }: PropertySearch) {
  if (!from && !to) return "";
  const range = from && to ? `De ${reais(from)} a ${reais(to)}` : from ? `A partir de ${reais(from)}` : `Até ${reais(to!)}`;
  return purpose === "rent" ? `${range} por mês` : range;
}

const bedroomsText = (count: number) => (count === 1 ? "1 quarto" : `${count} quartos`);

// One reason for each field that is filled: the API lists only what satisfies them all.
export const reasonsOfProperty = (search: PropertySearch, { bedrooms, category, city, district }: Offer) => [
  ...(search.purpose ? [search.purpose === "sale" ? "À venda" : "Para alugar"] : []),
  ...(search.city ? [`Cidade: ${city}`] : []),
  ...(search.districts.length ? [`Bairro: ${district}`] : []),
  ...(search.categories.length ? [categoryLabels[category]] : []),
  ...(search.bedrooms_from && typeof bedrooms === "number" ? [bedroomsText(bedrooms)] : []),
  ...(hasPrice(search) ? ["Preço dentro do que procura"] : []),
];

export function reasonsOfContact(search: PropertySearch, { category, city, district }: Omit<Offer, "bedrooms">) {
  const price = priceText(search);
  return [
    ...(search.purpose ? [search.purpose === "sale" ? "Quer comprar" : "Quer alugar"] : []),
    ...(search.city ? [`Cidade: ${city}`] : []),
    ...(search.districts.length ? [`Bairro: ${district}`] : []),
    ...(search.categories.length ? [`Quer ${categoryLabels[category].toLowerCase()}`] : []),
    ...(search.bedrooms_from ? [`Quer ${bedroomsText(search.bedrooms_from)} ou mais`] : []),
    ...(price ? [`Pode pagar ${price[0].toLowerCase()}${price.slice(1)}`] : []),
  ];
}
