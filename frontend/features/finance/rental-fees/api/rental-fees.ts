import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { answered, answeredBody } from "../../shared/api/answered";
import { financeKey } from "../../shared/api/use-books";

type Schemas = components["schemas"];

export type RentalFee = Schemas["RentalFeeDto"];
export type RentalFeeView = operations["listRentalFees"]["parameters"]["query"]["view"];
export type RentalFeeAnswer = Schemas["RentalFeeAnswerDto"];

export const rentalFeesScope = "rental-fees";
export const rentalFeesPerPage = 20;

export function useRentalFees(view: RentalFeeView, page: number) {
  return useQuery({
    queryKey: [...financeKey(rentalFeesScope), view, page],
    queryFn: () =>
      answeredBody(
        api.GET("/api/finance/rental-fees", { params: { query: { view, page, per_page: rentalFeesPerPage } } }),
      ),
    placeholderData: (previous, query) => (query?.queryKey[2] === view ? previous : undefined),
  });
}

export const confirmRentalFee = (id: string, body: Schemas["ConfirmRentalFeeBody"]) =>
  answered(api.POST("/api/finance/rental-fees/{id}/confirmation", { params: { path: { id } }, body }));

// The two answers about money go with the amount that the person saw.
export const answerRentalFee = ({ id, amount }: RentalFee, answer: RentalFeeAnswer) =>
  answered(
    api.PUT("/api/finance/rental-fees/{id}/review", {
      params: { path: { id } },
      body: answer === "already_recorded" || answer === "resolved" ? { answer, amount } : { answer },
    }),
  );
