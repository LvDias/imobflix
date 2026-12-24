import { keepPreviousData, useIsMutating, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { announceErasure, departed, forgetHere } from "@/features/customers/shared/api/erasure";
import type { ArrivalNotice } from "@/lib/session";
import { api, ApiError } from "@/lib/api/client";
import { activeAccountId, tellAccountChange } from "@/lib/api/send";
import type { components } from "@/lib/api/schema";
import { currentUserKey, startDepartureKey } from "@/lib/session";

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

export function useDepartureStart() {
  const queryClient = useQueryClient();
  // Of the whole tab: the page may close and open again while the first request is on its way.
  const isStarting = useIsMutating({ mutationKey: startDepartureKey }) > 0;
  const { mutateAsync } = useMutation({
    mutationKey: startDepartureKey,
    networkMode: "always",
    // The password must not wait in the cache.
    gcTime: 0,
    mutationFn: async (body: Schemas["StartDepartureBody"]) =>
      (await answer(api.POST("/api/member-departures/start", { body }))).id,
  });
  return {
    isStarting,
    start: mutateAsync,
    // Who leaves: the other tabs check the account. Who removes: they read the customers again.
    tellOtherTabs: (isLeaving: boolean) => (isLeaving ? tellAccountChange() : announceErasure(departed)),
    // Drops the page by itself when the account is gone.
    // The other tabs are told only when the account is gone: told without a connection, they would drop what was typed.
    checkOwnAccount: async () => {
      const before = queryClient.getQueryData<Schemas["CurrentUserDto"]>(currentUserKey);
      const { data } = await api.GET("/api/me").catch(() => ({ data: undefined }));
      if (data && activeAccountId(data.data) !== (before && activeAccountId(before))) tellAccountChange();
      await queryClient.refetchQueries({ queryKey: currentUserKey });
    },
    // The person already went to another page, which stays, with what was typed.
    forgetInThisTab: (notice?: ArrivalNotice) => {
      forgetHere(departed, notice);
      void queryClient.invalidateQueries({ predicate: ({ queryKey }) => queryKey[0] !== "customers" });
    },
  };
}

export function useRereadDeparture(preview: ReturnType<typeof useDeparturePreview>) {
  const queryClient = useQueryClient();
  return async () => {
    const [{ isSuccess }] = await Promise.all([
      preview.refetch(),
      queryClient.invalidateQueries({ queryKey: [...departureKey, "customers"] }),
    ]);
    return isSuccess;
  };
}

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
