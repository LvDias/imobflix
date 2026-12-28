import { createParser, parseAsInteger, useQueryStates } from "nuqs";
import { parseAsOption } from "@/components/shared/option-parser";
import { categoryLabels, type City } from "../shared/text";
import { useCities, useCityOptions, type OfferQuery } from "./api/use-offers";

export const sortLabels = {
  newest: "Mais recentes",
  price_asc: "Menor preço",
  price_desc: "Maior preço",
  area_desc: "Maior área",
};
// The address of the page speaks as the person does, and not as the API.
const sortNames = { newest: "recentes", price_asc: "menor-preco", price_desc: "maior-preco", area_desc: "maior-area" };

const parseAsCity = createParser<City>({
  parse: (value) => {
    const [, name, state] = /^(.+)-([A-Z]{2})$/.exec(value) ?? [];
    return name && state ? { name, state } : null;
  },
  serialize: ({ name, state }) => `${name}-${state}`,
  eq: (one, other) => one.name === other.name && one.state === other.state,
});
export const cityValue = parseAsCity.serialize;

const parsers = {
  cidade: parseAsCity,
  tipo: parseAsOption(categoryLabels),
  bairro: createParser({ parse: (value) => value || null, serialize: String }),
  de: parseAsInteger,
  ate: parseAsInteger,
  quartos: parseAsInteger,
  vagas: parseAsInteger,
  ordem: parseAsOption(sortNames),
  pagina: parseAsInteger,
};
const noFilters = { tipo: null, bairro: null, de: null, ate: null, quartos: null, vagas: null };
export type Filters = {
  tipo: keyof typeof categoryLabels | null;
  bairro: string | null;
  // In whole reais.
  de: number | null;
  ate: number | null;
  quartos: number | null;
  vagas: number | null;
};

const within = (value: number | null, last: number) => (value !== null && value >= 1 && value <= last ? value : null);
const maxReais = Math.floor(Number.MAX_SAFE_INTEGER / 100);
const reais = (value: number | null) => (value !== null && value >= 0 && value <= maxReais ? value : null);
const cents = (value: number | null) => (value === null ? undefined : value * 100);

export function useCatalogueAddress() {
  const [address, setAddress] = useQueryStates(parsers, { urlKeys: { de: "preco-de", ate: "preco-ate" } });
  const cities = useCities();
  const city = address.cidade ?? cities.data?.first_city ?? null;
  const isListed = Boolean(city && cities.data?.cities.some((one) => cityValue(one) === cityValue(city)));
  const options = useCityOptions(isListed ? city : null);

  // What the city does not have, or no longer has, filters nothing.
  const known = options.data;
  const tipo = address.tipo && known && !known.categories.includes(address.tipo) ? null : address.tipo;
  const bairro = address.bairro && known && !known.districts.includes(address.bairro) ? null : address.bairro;
  const de = reais(address.de);
  const upTo = reais(address.ate);
  const ate = de !== null && upTo !== null && upTo < de ? null : upTo;
  const quartos = within(address.quartos, 4);
  const vagas = within(address.vagas, 4);
  const ordem = !address.ordem || (address.ordem === "area_desc" && !tipo) ? "newest" : address.ordem;
  const page = within(address.pagina, 10) ?? 1;
  const filters: Filters = { tipo, bairro, de, ate, quartos, vagas };

  // A page asked for with a filter that is left out next would be spent for nothing.
  const isWaiting = options.isPending && Boolean(address.tipo ?? address.bairro);
  const query: OfferQuery | null =
    city && isListed && !isWaiting
      ? {
          state: city.state,
          city: city.name,
          category: tipo ?? undefined,
          district: bairro ?? undefined,
          min_price_cents: cents(de),
          max_price_cents: cents(ate),
          min_bedrooms: quartos ?? undefined,
          min_parking_spaces: vagas ?? undefined,
          sort: ordem === "newest" ? undefined : ordem,
          page,
        }
      : null;

  return {
    cities,
    options,
    city,
    isListed,
    filters,
    ordem,
    page,
    query,
    chosen: [tipo, bairro, de ?? ate, quartos, vagas].filter((choice) => choice !== null).length,
    change: (next: Partial<Filters> & { ordem?: keyof typeof sortLabels | null }) => setAddress({ ...next, pagina: null }),
    changeCity: (cidade: City) => setAddress({ cidade, tipo: null, bairro: null, pagina: null }),
    clear: () => setAddress({ ...noFilters, pagina: null }),
    goTo: (next: number) => setAddress({ pagina: next === 1 ? null : next }, { history: "push" }),
  };
}

export type CatalogueAddress = ReturnType<typeof useCatalogueAddress>;
