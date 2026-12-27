import { skipToken, useQuery } from "@tanstack/react-query";
import { ApiError, api } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { answered, answeredBody } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";

type Schemas = components["schemas"];

export type Commission = Schemas["CommissionDto"];
export type CommissionView = operations["listCommissions"]["parameters"]["query"]["view"];
export type Confirmation = Schemas["ConfirmCommissionBody"];

export type Partner = Schemas["CommissionPartnerDto"];
export type PartnerFields = Omit<Schemas["SaveCommissionPartnerBody"], "version">;
// One that is in a book: only it can be divided.
export type DividedCommission = Commission & { amount: number; book: NonNullable<Commission["book"]> };
export const isInBook = (commission: Commission): commission is DividedCommission =>
  typeof commission.amount === "number" && Boolean(commission.book);

export type SimilarIncome = Schemas["SimilarIncomeDto"];

export const commissionsScope = "commissions";
export const commissionsPerPage = 20;

export function useCommissions(view: CommissionView, page: number) {
  return useQuery({
    queryKey: [...financeKey(commissionsScope), view, page],
    queryFn: () =>
      answeredBody(
        api.GET("/api/finance/commissions", { params: { query: { view, page, per_page: commissionsPerPage } } }),
      ),
    placeholderData: (previous, query) => (query?.queryKey[2] === view ? previous : undefined),
  });
}

export function similarIncomeOf(error: unknown) {
  if (!(error instanceof ApiError) || error.detail?.code !== "similar_income") return undefined;
  return (error.detail as Schemas["ConfirmCommissionErrorDetail"]).similar_income;
}

// What the API asked about is kept as a reading of the book, to leave the memory as the others do: with the book, with the
// access or with the account. The steps to follow are on another page, so it waits there for as long as the form does.
export const similarIncomeKey = (bookId: string, commissionId: string) => [
  ...financeKey(bookId),
  "similar-income",
  commissionId,
];
export const useSimilarIncome = (bookId: string, commissionId: string) =>
  useQuery<SimilarIncome>({ queryKey: similarIncomeKey(bookId, commissionId), queryFn: skipToken, ...keptForReturn }).data;

const commissionPath = (id: string) => ({ params: { path: { id } } });

export const confirmCommission = (id: string, body: Confirmation) =>
  answered(api.POST("/api/finance/commissions/{id}/confirmation", { ...commissionPath(id), body }));
export const discardCommission = (id: string) =>
  answered(api.POST("/api/finance/commissions/{id}/discard", commissionPath(id)));
export const restoreCommission = (id: string) =>
  answered(api.POST("/api/finance/commissions/{id}/restore", commissionPath(id)));
export const resolveCommission = (id: string) =>
  answered(api.POST("/api/finance/commissions/{id}/resolution", commissionPath(id)));

const versioned = ({ id, version }: Commission) => ({ params: { path: { id }, query: { version } } });

export const saveCommissionPartner = ({ id, version }: Commission, fields: PartnerFields) =>
  answered(api.PUT("/api/finance/commissions/{id}/partner", { ...commissionPath(id), body: { ...fields, version } }));
export const removeCommissionPartner = (commission: Commission) =>
  answered(api.DELETE("/api/finance/commissions/{id}/partner", versioned(commission)));
export const settleCommissionPartner = ({ id, version }: Commission, passing: { date: string; account: string | null }) =>
  answered(
    api.POST("/api/finance/commissions/{id}/partner/settlement", { ...commissionPath(id), body: { ...passing, version } }),
  );
export const undoCommissionPartnerSettlement = (commission: Commission) =>
  answered(api.DELETE("/api/finance/commissions/{id}/partner/settlement", versioned(commission)));
