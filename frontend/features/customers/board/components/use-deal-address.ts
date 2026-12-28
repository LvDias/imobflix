import { createParser, createSerializer, parseAsInteger, parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useLabels } from "@/features/customers/shared/api/use-labels";
import { useAllMembers } from "@/features/customers/shared/api/use-members";
import { useStages } from "@/features/customers/shared/api/use-stages";
import { isRental } from "@/features/customers/shared/components/history-text";
import { sourceLabels } from "@/features/customers/shared/components/lead-sources";
import { parseAsOption } from "@/features/customers/shared/components/option-parser";
import { staysOutOfAddress } from "@/features/customers/shared/components/private-search";
import { useCurrentUser } from "@/lib/session";
import type { DealFilters } from "../api/use-deals";

export const sourceFilters = { ...sourceLabels, none: "Não informada" };
export const sortLabels = {
  last_change: "Última mudança",
  highest_value: "Maior valor",
  lowest_value: "Menor valor",
  due_date: "Prazo mais próximo",
};
export const mine = "eu";
export const nobody = "ninguem";

const uuid = /^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i;
const parseAsId = createParser({ parse: (value) => (uuid.test(value) ? value : null), serialize: String });

const address = {
  ver: parseAsStringLiteral(["lista"]),
  funil: parseAsStringLiteral(["aluguel"]),
  busca: createParser({
    parse: (value) => (staysOutOfAddress(value) ? null : value),
    serialize: String,
  }).withDefault(""),
  responsavel: createParser({
    parse: (value) => (value === mine || value === nobody || uuid.test(value) ? value : null),
    serialize: String,
  }),
  etiqueta: parseAsId,
  origem: parseAsOption(sourceFilters),
  imovel: parseAsString.withDefault(""),
  etapa: parseAsId,
  ordem: parseAsOption(sortLabels).withDefault("last_change"),
  pagina: parseAsInteger.withDefault(1),
  novo: parseAsStringLiteral(["1"]),
  cliente: parseAsId,
};

const viewLink = createSerializer(address);

export function useDealAddress() {
  const [values, setAddress] = useQueryStates(address);
  const { data: user } = useCurrentUser();
  const { data: members, isError: membersFailed } = useAllMembers();
  const { data: labels, isError: labelsFailed } = useLabels();
  const { data: allStages, isError: stagesFailed } = useStages();
  const hasRentals = allStages?.some(isRental) ?? false;
  const rentals = values.funil === "aluguel" && (!allStages || hasRentals);
  const stages = allStages?.filter((stage) => isRental(stage) === rentals);

  const known = (id: string | null, options: { id: string }[] | undefined) =>
    id && (!options || options.some((option) => option.id === id)) ? id : null;
  const byChoice = values.responsavel === mine || values.responsavel === nobody;
  const person = byChoice ? values.responsavel : known(values.responsavel, members);
  const label = known(values.etiqueta, labels);
  const showsList = values.ver === "lista";
  const stage = showsList ? known(values.etapa, stages) : null;

  const filters: DealFilters = {
    customer: values.busca || undefined,
    assignee: person === mine ? "me" : person === nobody ? "nobody" : (person ?? undefined),
    label_id: label ?? undefined,
    source: values.origem ?? undefined,
    property: values.imovel || undefined,
    // The board is of sales without it. The list would bring both.
    funnel: rentals ? "rent" : showsList && (hasRentals || user?.rent_funnel_enabled) ? "sale" : undefined,
  };
  const chosen = [person, label, values.origem, values.imovel, stage].filter(Boolean).length;
  const linkTo = (change: Partial<typeof values>) =>
    viewLink("/negocios", { ...values, pagina: null, novo: null, cliente: null, ...change });

  return {
    address: { ...values, responsavel: person, etiqueta: label, etapa: stage, pagina: Math.max(1, values.pagina) },
    setAddress,
    options: { members, labels, stages },
    failed: { members: membersFailed, labels: labelsFailed, stages: stagesFailed },
    filters,
    chosen,
    filtered: chosen > 0 || values.busca !== "",
    showsList,
    hasRentals,
    rentals,
    boardLink: linkTo({ ver: null }),
    listLink: linkTo({ ver: "lista" }),
    salesLink: linkTo({ funil: null, etapa: null }),
    rentalsLink: linkTo({ funil: "aluguel", etapa: null }),
    clearChosen: () =>
      setAddress({ responsavel: null, etiqueta: null, origem: null, imovel: null, etapa: null, pagina: null }),
    clearAll: () =>
      setAddress({
        busca: null,
        responsavel: null,
        etiqueta: null,
        origem: null,
        imovel: null,
        etapa: null,
        pagina: null,
      }),
  };
}

export type DealAddress = ReturnType<typeof useDealAddress>;
