import { parseAsString, useQueryStates } from "nuqs";
import { z } from "zod";
import { useOwnAddress } from "@/components/shared/use-own-address";
import type { Period } from "../../shared/periods";
import type { EntryQuery } from "../api/entries";
import { accountIn, cardIn, groupFilters, methods, statusFilters } from "../options";

const text = parseAsString.withDefault("");
const parsers = { busca: text, grupo: text, categoria: text, subcategoria: text, forma: text, situacao: text, origem: text, comissao: text, lancamento: text };

export type EntryFilters = Record<keyof typeof parsers, string>;
export type FilterName = keyof EntryFilters;

export const filterNames: FilterName[] = ["busca", "grupo", "categoria", "subcategoria", "forma", "situacao", "origem", "comissao", "lancamento"];
export const noFilters = Object.fromEntries(filterNames.map((name) => [name, ""])) as EntryFilters;

const idOrNothing = (id: string | null) => (z.guid().safeParse(id).success ? (id ?? "") : "");
const known = (options: { slug: string }[] | { value: string }[], chosen: string) =>
  options.some((option) => ("slug" in option ? option.slug : option.value) === chosen) ? chosen : "";

export function useEntryFilters() {
  const [read, setAddress] = useQueryStates({ ...parsers, pagina: parseAsString });
  const address = useOwnAddress(read);
  const categoria = idOrNothing(address.categoria);
  const filters: EntryFilters = {
    busca: address.busca.trim().slice(0, 200),
    grupo: known(groupFilters, address.grupo),
    categoria,
    subcategoria: categoria && idOrNothing(address.subcategoria),
    forma: known(methods, address.forma),
    situacao: known(statusFilters, address.situacao),
    origem: idOrNothing(accountIn(address.origem) ?? cardIn(address.origem)) && address.origem,
    comissao: idOrNothing(address.comissao),
    lancamento: idOrNothing(address.lancamento),
  };
  const page = /^[1-9]\d{0,5}$/.test(address.pagina ?? "") ? Number(address.pagina) : 1;

  // The one entry of a link is not filtered: any change of the filters goes back to the list.
  const change = (changed: Partial<EntryFilters>) => {
    const next = Object.fromEntries(Object.entries({ ...changed, lancamento: "" }).map(([name, value]) => [name, value || null]));
    void setAddress({ ...next, pagina: null });
  };
  const goTo = (next: number) => void setAddress({ pagina: next === 1 ? null : String(next) }, { history: "push" });

  return { filters, page, change, goTo };
}

export const countOf = (filters: EntryFilters, names: FilterName[]) => names.filter((name) => filters[name]).length;

export function toEntryQuery(filters: EntryFilters, { year, month, wholeYear }: Period, page: number): EntryQuery {
  const groups = groupFilters.find(({ value }) => value === filters.grupo)?.groups;
  return {
    ...(filters.comissao ? { commission: filters.comissao } : { year, month: wholeYear ? undefined : month }),
    text: filters.busca || undefined,
    group: groups?.join(","),
    category: filters.categoria || undefined,
    subcategory: filters.subcategoria || undefined,
    payment_method: methods.find(({ slug }) => slug === filters.forma)?.value,
    status: statusFilters.find(({ value }) => value === filters.situacao)?.status,
    account: accountIn(filters.origem) ?? undefined,
    card: cardIn(filters.origem) ?? undefined,
    page,
  };
}
