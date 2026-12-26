import { useQuery } from "@tanstack/react-query";
import { useId } from "react";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answered } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";

type Schemas = components["schemas"];

export type Transfer = Schemas["TransferDto"];
export type TransferSide = Schemas["TransferSideDto"];

// Each opening reads by itself and starts from the version of now, and its reading waits for the page to come back.
export function useTransfer(id: string) {
  const opening = useId();
  return useQuery({
    queryKey: [...financeKey("transfers"), id, opening],
    queryFn: () => answered(api.GET("/api/finance/transfers/{id}", { params: { path: { id } } })),
    ...keptForReturn,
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
