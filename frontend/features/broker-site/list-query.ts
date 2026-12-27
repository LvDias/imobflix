import { purposeWords } from "./links";
import { categoryLabels } from "./text";
import type { Category, ListingPage, Purpose } from "./types";

type Asked = Record<string, string | string[] | undefined>;

export type Filters = {
  purpose?: Purpose;
  category?: Category;
  city?: string;
  district?: string;
  // As it was typed: a value that is not a price goes back to its field.
  from?: string;
  until?: string;
  bedrooms?: number;
  parking?: number;
  sort?: keyof typeof sorts;
  page: number;
};

const sorts = { "menor-preco": "price_asc", "maior-preco": "price_desc", "maior-area": "area_desc" } as const;

const keyOf = <Key extends string>(words: Record<Key, string>, word?: string) =>
  (Object.keys(words) as Key[]).find((key) => words[key] === word);

// Whole reais. Undefined: it is not a price.
export function readReais(text: string) {
  const amount = text.replace(/R\$|\s/gi, "").replace(/,00?$/, "");
  if (!/^(\d{1,12}|[1-9]\d{0,2}(\.\d{3}){1,3})$/.test(amount)) return undefined;
  return Number(amount.replaceAll(".", ""));
}

export function readFilters(asked: Asked): Filters {
  const read = (name: string) => {
    const value = asked[name];
    return (Array.isArray(value) ? value[0] : value)?.trim() || undefined;
  };
  const atLeast = (name: string) => (/^[1-4]$/.test(read(name) ?? "") ? Number(read(name)) : undefined);
  const category = read("tipo");
  const isCategory = category !== undefined && Object.hasOwn(categoryLabels, category);
  const sort = read("ordem");
  const page = Number(read("pagina"));
  return {
    purpose: keyOf(purposeWords, read("finalidade")),
    category: isCategory ? (category as Category) : undefined,
    city: read("cidade"),
    district: read("bairro"),
    from: read("preco-de"),
    until: read("preco-ate"),
    bedrooms: atLeast("quartos"),
    parking: atLeast("vagas"),
    // Areas compare only inside one type: a farm is measured in hectares.
    sort:
      sort && Object.hasOwn(sorts, sort) && (sort !== "maior-area" || isCategory) ? (sort as Filters["sort"]) : undefined,
    page: Number.isInteger(page) && page > 0 && page < 1e6 ? page : 1,
  };
}

export function pricesOf({ from, until }: Filters) {
  const least = from === undefined ? undefined : readReais(from);
  const most = until === undefined ? undefined : readReais(until);
  return {
    least,
    most,
    isFromWrong: from !== undefined && least === undefined,
    isUntilWrong: until !== undefined && most === undefined,
    isReversed: least !== undefined && most !== undefined && least > most,
  };
}

export function toApiQuery(filters: Filters) {
  const { least, most, isReversed } = pricesOf(filters);
  return {
    purpose: filters.purpose,
    category: filters.category,
    city: filters.city,
    district: filters.district,
    min_price_cents: least === undefined || isReversed ? undefined : least * 100,
    max_price_cents: most === undefined || isReversed ? undefined : most * 100,
    min_bedrooms: filters.bedrooms,
    min_parking_spaces: filters.parking,
    sort: filters.sort && sorts[filters.sort],
    page: filters.page,
  };
}

// A filter that this site does not have is ignored.
export function onlyKnown(filters: Filters, { categories, cities, districts }: ListingPage["facets"]): Filters {
  const has = (places: { name: string }[], name?: string) => places.some((place) => place.name === name);
  const category = categories.some((item) => item.category === filters.category) ? filters.category : undefined;
  return {
    ...filters,
    category,
    city: has(cities, filters.city) ? filters.city : undefined,
    district: has(districts, filters.district) ? filters.district : undefined,
    sort: filters.sort === "maior-area" && !category ? undefined : filters.sort,
  };
}

export function withFilters(list: string, filters: Filters) {
  const query = new URLSearchParams();
  const add = (name: string, value?: string | number) => value !== undefined && query.set(name, String(value));
  add("finalidade", filters.purpose && purposeWords[filters.purpose]);
  add("tipo", filters.category);
  add("cidade", filters.city);
  add("bairro", filters.district);
  add("preco-de", filters.from);
  add("preco-ate", filters.until);
  add("quartos", filters.bedrooms);
  add("vagas", filters.parking);
  add("ordem", filters.sort);
  add("pagina", filters.page > 1 ? filters.page : undefined);
  return query.size ? `${list}?${query}` : list;
}
