import { useQuery } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered, answeredBody } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";

type Schemas = components["schemas"];

export type Charge = Schemas["ChargeDto"];
export type ChargePayment = Schemas["ChargePaymentDto"];
export type ChargeList = Schemas["ChargeListResponse"];
export type ChargeFields = Omit<Schemas["UpdateChargeBody"], "version">;

const recordOf = ({ book_id, id }: Charge) => ({ params: { path: { book_id, id } } });

export function useCharges(bookId: string) {
  return useQuery({
    queryKey: [...financeKey(bookId), "charges"],
    ...keptForReturn,
    queryFn: () =>
      answeredBody(api.GET("/api/finance/books/{book_id}/charges", { params: { path: { book_id: bookId } } })),
  });
}

export function useLastPayments(charge: Charge) {
  return useQuery({
    queryKey: [...financeKey(charge.book_id), "charge-payments", charge.id],
    queryFn: async () =>
      (await answeredBody(api.GET("/api/finance/books/{book_id}/charges/{id}", recordOf(charge)))).payments,
  });
}

export const registerCharge = (book_id: string, body: Schemas["RegisterChargeBody"]) =>
  answered(api.POST("/api/finance/books/{book_id}/charges", { params: { path: { book_id } }, body }));

export const updateCharge = (charge: Charge, fields: ChargeFields) =>
  answered(
    api.PUT("/api/finance/books/{book_id}/charges/{id}", {
      ...recordOf(charge),
      body: { ...fields, version: charge.version },
    }),
  );

export const setChargeActive = (charge: Charge, is_active: boolean) =>
  answered(
    api.PUT("/api/finance/books/{book_id}/charges/{id}/activation", {
      ...recordOf(charge),
      body: { version: charge.version, is_active },
    }),
  );

export const endCharge = (charge: Charge) =>
  answered(
    api.POST("/api/finance/books/{book_id}/charges/{id}/end", {
      ...recordOf(charge),
      body: { version: charge.version },
    }),
  );

export const payCharge = (charge: Charge, body: Omit<Schemas["PayChargeBody"], "version">) =>
  answered(
    api.POST("/api/finance/books/{book_id}/charges/{id}/payments", {
      ...recordOf(charge),
      body: { ...body, version: charge.version },
    }),
  );

export const undoPayment = ({ book_id, id }: Charge, payment_id: string) =>
  answered(
    api.DELETE("/api/finance/books/{book_id}/charges/{id}/payments/{payment_id}", {
      params: { path: { book_id, id, payment_id } },
    }),
  );
