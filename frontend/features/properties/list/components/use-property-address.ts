import { createParser, parseAsInteger, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useState } from "react";
import { parseAsOption } from "@/components/shared/option-parser";
import { staysOutOfAddress } from "@/components/shared/private-search";
import { usePlaces, type PropertyFilters } from "../../shared/api/use-properties";
import { categoryLabels, keysOf, priceKindLabels, statuses, type PropertyStatus } from "../../shared/options";

type StatusFilter = PropertyStatus | "all";

const statusNames = Object.fromEntries(keysOf(statuses).map((status) => [status, statuses[status].label]));
export const statusLabels = { ...statusNames, all: "Todas" } as Record<StatusFilter, string>;
export const sortLabels = {
  updated: "Alterados por último",
  price_asc: "Menor preço",
  price_desc: "Maior preço",
  area_desc: "Maior área",
  area_asc: "Menor área",
};
export const authorizationLabels = {
  in_force: "Em vigor",
  expiring: "Vencendo ou vencida",
  missing: "Sem autorização",
};
type Sort = keyof typeof sortLabels;
export const isPriceSort = (sort: Sort) => sort === "price_asc" || sort === "price_desc";

export type City = { state: string; city: string };

// Two states can have a city with the same name.
const parseAsCity = createParser<City>({
  parse: (value) => {
    const [, city, state] = /^(.+)-([A-Z]{2})$/.exec(value) ?? [];
    return city && state ? { city, state } : null;
  },
  serialize: ({ city, state }) => `${city}-${state}`,
  eq: (one, other) => one.city === other.city && one.state === other.state,
});
export const cityValue = parseAsCity.serialize;

const parsers = {
  busca: createParser({
    parse: (value) => (staysOutOfAddress(value) ? null : value),
    serialize: String,
  }).withDefault(""),
  finalidade: parseAsOption(priceKindLabels),
  situacao: parseAsOption(statusLabels),
  autorizacao: parseAsOption(authorizationLabels),
  categoria: parseAsOption(categoryLabels),
  cidade: parseAsCity,
  bairro: createParser({ parse: (value) => value || null, serialize: String }),
  de: parseAsInteger,
  ate: parseAsInteger,
  quartos: parseAsInteger,
  ordem: parseAsOption(sortLabels).withDefault("updated"),
  pagina: parseAsInteger.withDefault(1),
  novo: parseAsStringLiteral(["1"]),
};

const noChoices = {
  finalidade: null,
  situacao: null,
  autorizacao: null,
  categoria: null,
  cidade: null,
  bairro: null,
  de: null,
  ate: null,
  quartos: null,
  pagina: null,
};

export function usePropertyAddress() {
  const [address, setAddress] = useQueryStates(parsers);
  // What cannot be in the address of the page stays only here, to be shown with the reason.
  const [hiddenSearch, setHiddenSearch] = useState("");
  // The page stays hidden after leaving: a link that brings its own filters must not find the refused search.
  useEffect(() => () => setHiddenSearch(""), []);
  const places = usePlaces();

  const search = hiddenSearch || address.busca;
  const { finalidade, situacao, autorizacao, categoria } = address;
  const place = places.data?.find(({ city, state }) => address.cidade?.city === city && address.cidade.state === state);
  const cidade = places.data && !place ? null : address.cidade;
  const bairro = !cidade || (place && address.bairro && !place.districts.includes(address.bairro)) ? null : address.bairro;
  const inRange = (cents: number | null) => (finalidade && cents !== null && cents >= 0 ? cents : null);
  const de = inRange(address.de);
  const last = inRange(address.ate);
  const ate = last !== null && de !== null && last < de ? null : last;
  const quartos = address.quartos && address.quartos >= 1 && address.quartos <= 5 ? address.quartos : null;
  const ordem = !finalidade && isPriceSort(address.ordem) ? "updated" : address.ordem;

  const filters: PropertyFilters = {
    text: search || undefined,
    purpose: finalidade ?? undefined,
    status: situacao ?? undefined,
    authorization: autorizacao ?? undefined,
    category: categoria ?? undefined,
    state: cidade?.state,
    city: cidade?.city,
    district: bairro ?? undefined,
    price_from: de ?? undefined,
    price_to: ate ?? undefined,
    bedrooms_from: quartos ?? undefined,
    sort: ordem === "updated" ? undefined : ordem,
  };
  const chosen = [finalidade, situacao, autorizacao, categoria, cidade, bairro, de ?? ate, quartos].filter(
    (choice) => choice !== null,
  ).length;

  return {
    values: { finalidade, situacao, autorizacao, categoria, cidade, bairro, de, ate, quartos, ordem },
    page: Math.max(1, address.pagina),
    isAdding: address.novo !== null,
    places,
    search,
    refused: staysOutOfAddress(search),
    filters,
    chosen,
    change(next: Parameters<typeof setAddress>[0] & object) {
      return setAddress({ ...next, pagina: null });
    },
    applySearch(text: string) {
      const hidden = staysOutOfAddress(text);
      setHiddenSearch(hidden ? text : "");
      void setAddress({ busca: hidden ? null : text || null, pagina: null });
    },
    clearChoices: () => setAddress(noChoices),
    clearAll() {
      setHiddenSearch("");
      return setAddress({ ...noChoices, busca: null });
    },
    goTo: (page: number) => setAddress({ pagina: page === 1 ? null : page }, { history: "push" }),
    setAdding: (adding: boolean) => setAddress({ novo: adding ? "1" : null }),
  };
}

export type PropertyAddress = ReturnType<typeof usePropertyAddress>;
