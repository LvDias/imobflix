import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered, answeredBody } from "../../shared/api/answered";
import type { Entry } from "../../shared/api/entry-invoice";
import { financeKey } from "../../shared/api/use-books";

type Schemas = components["schemas"];

export type Reconciled = Schemas["ReconciledEntryDto"];
export type Counterpart = Schemas["ReconciliationCounterpartDto"];
export type Totals = Schemas["ReconciliationTotalsDto"];

export const rowsPerPage = 20;

export function useReconciliation(
  companyId: string,
  personalId: string,
  view: { year: number; paired: boolean; page: number },
) {
  const scope = [...financeKey(companyId), "reconciliation", personalId];
  return useQuery({
    queryKey: [...scope, view],
    queryFn: async () => {
      const query = { company_book: companyId, personal_book: personalId, ...view, per_page: rowsPerPage };
      const body = await answeredBody(api.GET("/api/finance/reconciliation", { params: { query } }));
      return { ...body, paired: view.paired, year: view.year };
    },
    placeholderData: (previous, query) =>
      scope.every((part, index) => query?.queryKey[index] === part) ? previous : undefined,
  });
}

const chosen = (book: string, { id, version }: Entry) => ({ book, id, version });

export const pairEntries = (companyId: string, entry: Entry, personalId: string, other: Entry) =>
  answered(
    api.POST("/api/finance/pairs", {
      body: { entry: chosen(companyId, entry), counterpart: chosen(personalId, other) },
    }),
  );

export const unpairTransfer = (id: string, version: string) =>
  answered(api.DELETE("/api/finance/transfers/{id}/pair", { params: { path: { id }, query: { version } } }));

export const registerMissingSide = (
  companyId: string,
  entry: Entry,
  body: Omit<Schemas["RegisterMissingSideBody"], "entry">,
) => answered(api.POST("/api/finance/missing-sides", { body: { ...body, entry: chosen(companyId, entry) } }));
