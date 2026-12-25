import { queryOptions, skipToken, useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered, answeredBody } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";

type Schemas = components["schemas"];

export type CardDebt = Schemas["CardDebtDto"];
export type CardDebtFields = Schemas["CardDebtFields"];
export type CardDebtList = Schemas["CardDebtListResponse"];
export type Payoff = Schemas["PayoffDto"];
export type Simulation = Schemas["PayoffSimulationDto"];
export type Loan = Schemas["LoanDto"];
export type LoanFields = Schemas["LoanFields"];
export type LoanPayment = Schemas["LoanPaymentDto"];

const inBook = (book_id: string) => ({ params: { path: { book_id } } });
const recordOf = (book_id: string, { id }: { id: string }) => ({ params: { path: { book_id, id } } });
const versionOf = (book_id: string, { id, version }: { id: string; version: number }) => ({
  params: { path: { book_id, id }, query: { version } },
});

export function useCardDebts(bookId: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "card-debts"],
    ...keptForReturn,
    queryFn: () => answeredBody(api.GET("/api/finance/books/{book_id}/card-debts", inBook(bookId))),
  });
}

export function useSimulation(bookId: string, extra: number | null) {
  return useQuery({
    queryKey: [...financeKey(bookId), "payoff-simulation", extra],
    queryFn:
      extra === null
        ? skipToken
        : () =>
            answered(
              api.GET("/api/finance/books/{book_id}/payoff-simulation", {
                params: { path: { book_id: bookId }, query: { extra } },
              }),
            ),
  });
}

export function saveCardDebt(bookId: string, opened: CardDebt | undefined, fields: CardDebtFields, action_id: string) {
  if (!opened) {
    return answered(
      api.POST("/api/finance/books/{book_id}/card-debts", { ...inBook(bookId), body: { ...fields, action_id } }),
    );
  }
  return answered(
    api.PUT("/api/finance/books/{book_id}/card-debts/{id}", {
      ...recordOf(bookId, opened),
      body: { ...fields, version: opened.version },
    }),
  );
}

export const removeCardDebt = (bookId: string, debt: CardDebt) =>
  answered(api.DELETE("/api/finance/books/{book_id}/card-debts/{id}", versionOf(bookId, debt)));

export const loansQuery = (bookId: string) =>
  queryOptions({
    queryKey: [...financeKey(bookId), "loans"],
    ...keptForReturn,
    queryFn: () => answeredBody(api.GET("/api/finance/books/{book_id}/loans", inBook(bookId))),
  });

export const useLoans = (bookId: string) => useQuery(loansQuery(bookId));

export function saveLoan(bookId: string, opened: Loan | undefined, fields: LoanFields, action_id: string) {
  if (!opened) {
    return answered(
      api.POST("/api/finance/books/{book_id}/loans", { ...inBook(bookId), body: { ...fields, action_id } }),
    );
  }
  return answered(
    api.PUT("/api/finance/books/{book_id}/loans/{id}", {
      ...recordOf(bookId, opened),
      body: { ...fields, version: opened.version },
    }),
  );
}

export const removeLoan = (bookId: string, loan: Loan) =>
  answered(api.DELETE("/api/finance/books/{book_id}/loans/{id}", versionOf(bookId, loan)));

export function useLoanPayments(bookId: string, loan: Loan) {
  return useQuery({
    queryKey: [...financeKey(bookId), "loan-payments", loan.id],
    queryFn: () => answered(api.GET("/api/finance/books/{book_id}/loans/{id}/payments", recordOf(bookId, loan))),
  });
}

export const payLoan = (bookId: string, loan: Loan, body: Schemas["PayLoanBody"]) =>
  answered(api.POST("/api/finance/books/{book_id}/loans/{id}/payments", { ...recordOf(bookId, loan), body }));

export const undoLoanPayment = (book_id: string, { id }: Loan, payment_id: string) =>
  answered(
    api.DELETE("/api/finance/books/{book_id}/loans/{id}/payments/{payment_id}", {
      params: { path: { book_id, id, payment_id } },
    }),
  );
