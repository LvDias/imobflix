import { parseAsInteger, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useState } from "react";
import { parseAsOption } from "@/components/shared/option-parser";
import { staysOutOfAddress } from "@/components/shared/private-search";
import {
  knownPlace,
  parseAsCity,
  parseAsSearch,
  parseAsText,
  validBedrooms,
  validRange,
} from "../../list/components/address-parts";
import { useDevelopmentPlaces, type DevelopmentFilters } from "../api/use-developments";
import { worksLabels } from "../format";

export const sortLabels = {
  updated: "Alterados por último",
  price_asc: "Menor preço",
  delivery_asc: "Entrega mais próxima",
};

const parsers = {
  busca: parseAsSearch,
  cidade: parseAsCity,
  bairro: parseAsText,
  obra: parseAsOption(worksLabels),
  quartos: parseAsInteger,
  de: parseAsInteger,
  ate: parseAsInteger,
  ordem: parseAsOption(sortLabels).withDefault("updated"),
  pagina: parseAsInteger.withDefault(1),
  novo: parseAsStringLiteral(["1"]),
};

const noChoices = { cidade: null, bairro: null, obra: null, quartos: null, de: null, ate: null, pagina: null };

export function useDevelopmentAddress() {
  const [address, setAddress] = useQueryStates(parsers);
  // What cannot be in the address of the page stays only here, to be shown with the reason.
  const [hiddenSearch, setHiddenSearch] = useState("");
  // The page stays hidden after leaving: a link that brings its own filters must not find the refused search.
  useEffect(() => () => setHiddenSearch(""), []);
  const places = useDevelopmentPlaces();

  const search = hiddenSearch || address.busca;
  const { obra, ordem } = address;
  const { cidade, bairro } = knownPlace(places.data, address);
  const { de, ate } = validRange(address);
  const quartos = validBedrooms(address.quartos);

  const filters: DevelopmentFilters = {
    text: search || undefined,
    state: cidade?.state,
    city: cidade?.city,
    district: bairro ?? undefined,
    works: obra ?? undefined,
    bedrooms_from: quartos ?? undefined,
    price_from: de ?? undefined,
    price_to: ate ?? undefined,
    sort: ordem === "updated" ? undefined : ordem,
  };

  return {
    values: { cidade, bairro, obra, quartos, de, ate, ordem },
    page: Math.max(1, address.pagina),
    isAdding: address.novo !== null,
    places,
    search,
    refused: staysOutOfAddress(search),
    filters,
    chosen: [cidade, bairro, obra, quartos, de ?? ate].filter((choice) => choice !== null).length,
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

export type DevelopmentAddress = ReturnType<typeof useDevelopmentAddress>;
