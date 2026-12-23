import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";

type Schemas = components["schemas"];

export type Transfer = Schemas["TransferDto"];
export type TransferSide = Schemas["TransferSideDto"];

export function useTransfer(id: string) {
  return useQuery({
    queryKey: [...financeKey("transfers"), id],
    queryFn: () => answered(api.GET("/api/finance/transfers/{id}", { params: { path: { id } } })),
    gcTime: 0,
  });
}

export const registerTransfer = (body: Schemas["RegisterTransferBody"]) =>
  answered(api.POST("/api/finance/transfers", { body }));

export const registerPersonalMoney = (body: Schemas["RegisterPersonalMoneyBody"]) =>
  answered(api.POST("/api/finance/personal-money-expenses", { body }));

export const updateTransfer = (id: string, body: Schemas["UpdateTransferBody"]) =>
  answered(api.PUT("/api/finance/transfers/{id}", { params: { path: { id } }, body }));

export const removeTransfer = ({ id, version }: Transfer) =>
  answered(api.DELETE("/api/finance/transfers/{id}", { params: { path: { id }, query: { version } } }));
