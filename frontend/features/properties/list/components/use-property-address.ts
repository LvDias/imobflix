import { parseAsInteger, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useState } from "react";
import { parseAsOption } from "@/components/shared/option-parser";
import { staysOutOfAddress } from "@/components/shared/private-search";
import { useCurrentUser } from "@/lib/session";
import { useCaptors, useInAgency, usePlaces, usePropertyPermissions, useSearchesOwners, type PropertyFilters } from "../../shared/api/use-properties";
import { categoryLabels, keysOf, priceKindLabels, statuses, type PropertyStatus } from "../../shared/options";
import { knownPlace, nobody, parseAsCaptor, parseAsCity, parseAsSearch, parseAsText, validBedrooms, validRange } from "./address-parts";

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
// Whose each property of an agency is.
export const sideLabels = { agency: "Da imobiliária", captors: "Dos corretores", mine: "Meus" };
type Sort = keyof typeof sortLabels;
export const isPriceSort = (sort: Sort) => sort === "price_asc" || sort === "price_desc";

const parsers = {
  busca: parseAsSearch,
  finalidade: parseAsOption(priceKindLabels),
  situacao: parseAsOption(statusLabels),
  autorizacao: parseAsOption(authorizationLabels),
  de_quem: parseAsOption(sideLabels),
  captador: parseAsCaptor,
  repetido: parseAsStringLiteral(["sim"]),
  chegada: parseAsStringLiteral(["pendentes"]),
  categoria: parseAsOption(categoryLabels),
  cidade: parseAsCity,
  bairro: parseAsText,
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
  de_quem: null,
  captador: null,
  repetido: null,
  chegada: null,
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
  // What cannot be in the address of the page stays only here.
  const [hiddenSearch, setHiddenSearch] = useState("");
  // Its page too, or going back would show that page of all the properties. It is of these filters and this order only.
  const [hiddenPage, setHiddenPage] = useState({ number: 1, of: "" });
  // The page stays hidden after leaving: a link that brings its own filters must not find this search.
  useEffect(() => () => setHiddenSearch(""), []);
  const places = usePlaces();
  const inAgency = useInAgency();
  const { canManage } = usePropertyPermissions();
  const searchesOwners = useSearchesOwners();
  const captors = useCaptors(inAgency);

  const search = hiddenSearch || address.busca;
  const { finalidade, situacao, autorizacao, categoria } = address;
  // An assistant sees only the ones of the agency, and is the captor of none.
  const isAssistant = useCurrentUser().data?.workspace?.role === "assistant";
  // A broker sees none of the other brokers' own.
  const canAskWhose = inAgency && !isAssistant && (canManage || address.de_quem !== "captors");
  const de_quem = canAskWhose ? address.de_quem : null;
  const isKnown =
    address.captador === nobody
      ? canManage
      : !captors.data || captors.data.some(({ member_id }) => member_id === address.captador);
  const captador = inAgency && isKnown ? address.captador : null;
  const repetido = inAgency && canManage ? address.repetido : null;
  // None arrives in an agency.
  const chegada = inAgency ? null : address.chegada;
  const { cidade, bairro } = knownPlace(places.data, address);
  const { de, ate } = finalidade ? validRange(address) : { de: null, ate: null };
  const quartos = validBedrooms(address.quartos);
  const ordem = !finalidade && isPriceSort(address.ordem) ? "updated" : address.ordem;

  const filters: PropertyFilters = {
    text: search || undefined,
    purpose: finalidade ?? undefined,
    status: situacao ?? undefined,
    authorization: autorizacao ?? undefined,
    belongs_to: de_quem ?? undefined,
    captor: captador === nobody ? undefined : (captador ?? undefined),
    without_captor: captador === nobody ? true : undefined,
    may_be_repeated: repetido ? true : undefined,
    arrival: chegada ? "pending" : undefined,
    category: categoria ?? undefined,
    state: cidade?.state,
    city: cidade?.city,
    district: bairro ?? undefined,
    price_from: de ?? undefined,
    price_to: ate ?? undefined,
    bedrooms_from: quartos ?? undefined,
    sort: ordem === "updated" ? undefined : ordem,
  };
  const listed = JSON.stringify(filters);
  const chosen = [
    finalidade,
    situacao,
    autorizacao,
    de_quem,
    captador,
    repetido,
    chegada,
    categoria,
    cidade,
    bairro,
    de ?? ate,
    quartos,
  ].filter((choice) => choice !== null).length;

  return {
    values: { finalidade, situacao, autorizacao, de_quem, captador, repetido, chegada, categoria, cidade, bairro, de, ate, quartos, ordem },
    page: hiddenSearch ? (hiddenPage.of === listed ? hiddenPage.number : 1) : Math.max(1, address.pagina),
    isAdding: address.novo !== null,
    places,
    captors,
    isAssistant,
    search,
    refused: staysOutOfAddress(search),
    searchesOwners,
    filters,
    chosen,
    change(next: Parameters<typeof setAddress>[0] & object) {
      return setAddress({ ...next, pagina: null });
    },
    applySearch(text: string) {
      const hidden = searchesOwners || staysOutOfAddress(text);
      setHiddenSearch(hidden ? text : "");
      setHiddenPage({ number: 1, of: "" });
      void setAddress({ busca: hidden ? null : text || null, pagina: null });
    },
    clearChoices: () => setAddress(noChoices),
    clearAll() {
      setHiddenSearch("");
      return setAddress({ ...noChoices, busca: null });
    },
    goTo(page: number) {
      if (hiddenSearch) setHiddenPage({ number: page, of: listed });
      else void setAddress({ pagina: page === 1 ? null : page }, { history: "push" });
    },
    setAdding: (adding: boolean) => setAddress({ novo: adding ? "1" : null }),
  };
}

export type PropertyAddress = ReturnType<typeof usePropertyAddress>;
