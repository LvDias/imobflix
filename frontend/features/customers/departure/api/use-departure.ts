import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type DeparturePreview = Schemas["DeparturePreviewDto"];
export type Amounts = DeparturePreview["goes"];
export type HeldDeal = DeparturePreview["held_deals"][number];
export type HeldCustomer = DeparturePreview["held_customers"][number];
export type ContestableDeal = DeparturePreview["contestable_deals"][number];
export type DepartingCustomer = Schemas["DepartureCustomerDto"];
export type CustomerParts = Schemas["DepartureCustomerDetailDto"];
export type Group = "goes" | "stays";

export const customersPerPage = 20;
const departureKey = ["customers", "departure"];

// Without a member, the departure of the reader.
export function useDeparturePreview(memberId: string | undefined, enabled: boolean) {
  return useQuery({
    queryKey: [...departureKey, "preview", memberId],
    enabled,
    queryFn: ({ signal }) =>
      answer(api.GET("/api/departure-preview", { params: { query: { member_id: memberId } }, signal })),
  });
}

export function useDepartingCustomers(group: Group, text: string, page: number) {
  return useQuery({
    queryKey: [...departureKey, "customers", group, text, page],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/departure-preview/customers", {
        params: { query: { group, text: text || undefined, page, per_page: customersPerPage } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
  });
}

export function useCustomerParts(id: string) {
  return useQuery({
    queryKey: [...departureKey, "customer", id],
    queryFn: ({ signal }) =>
      answer(api.GET("/api/departure-preview/customers/{id}", { params: { path: { id } }, signal })),
  });
}
