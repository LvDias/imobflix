import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { erasuresToConfirmKey } from "@/features/customers/shared/api/use-erasures";

type Schemas = components["schemas"];

export type DepartedProperty = Schemas["DepartedPropertyDto"];
export type MyDepartedProperty = Schemas["MyDepartedPropertyDto"];
export type SettledDeal = Schemas["SettledDealDto"];
export type MyDeparture = Schemas["MyDepartureDto"];
export type MemberDeparture = Schemas["MemberDepartureDto"];

export type FoundCustomer = Schemas["FoundCustomerDto"];
export type CustomerRequest = Schemas["CustomerRequestDto"];

export type BrokerRequest = Schemas["BrokerRequestDto"];
export type ErasureToConfirm = Schemas["ErasureToConfirmDto"];
export type SearchedCustomer = { number: string; name: string };
export type NewCustomerRequest = Schemas["RecordCustomerRequestBody"];

export const departuresPerPage = 20;
const recordKey = ["customers", "departure-record"];
export const mineKey = [...recordKey, "mine"];

type Result<Data> = Promise<{ data?: Data; error?: ConstructorParameters<typeof ApiError>[1]; response: Response }>;

async function whole<Data>(request: Result<Data>) {
  const { data, error, response } = await request;
  if (!data) throw new ApiError(response, error);
  return data;
}

async function done(request: Result<unknown>) {
  const { error, response } = await request;
  if (!response.ok) throw new ApiError(response, error);
}

export function useMyDepartures(page: number, enabled = true) {
  return useQuery({
    enabled,
    queryKey: [...recordKey, "mine", "list", page],
    queryFn: ({ signal }) =>
      whole(api.GET("/api/departures", { params: { query: { page, per_page: departuresPerPage } }, signal })),
    placeholderData: keepPreviousData,
  });
}

export const isWaiting = (departure: MyDeparture) =>
  departure.customers_waiting > 0 || departure.properties_total > departure.properties_arrived;

// Only there does silence erase: not for a customer that has already arrived, nor in a request to correct.
export const hasTerm = ({ customers_waiting, held_deals, requests_until }: MyDeparture) =>
  customers_waiting > 0 || held_deals > 0 || Boolean(requests_until);

// The ones that a hold keeps in the agency do not move by themselves.
const isOnTheWay = ({ data, properties }: Schemas["MyDepartureResponse"]) =>
  data.customers_waiting > 0 || properties.some(({ has_left, arrived_as }) => has_left && !arrived_as);

// Without an individual account nothing arrives. While the delivery is paused, and the page says it, only to
// know when it is back.
function readAgainIn(read: Schemas["MyDepartureResponse"] | undefined, hasAccount: boolean) {
  if (!read) return false;
  if (read.data.is_delivery_paused) return (isWaiting(read.data) || hasTerm(read.data)) && 5 * 60_000;
  return hasAccount && isOnTheWay(read) && 30_000;
}

export function useMyDeparture(id: string, hasAccount: boolean) {
  return useQuery({
    queryKey: [...recordKey, "mine", "one", id],
    queryFn: ({ signal }) => whole(api.GET("/api/departures/{id}", { params: { path: { id } }, signal })),
    refetchInterval: ({ state: { data } }) => readAgainIn(data, hasAccount),
  });
}

// "one" in the key: it says the name of customers, so a tab that read it is replaced when one is erased.
export function useCustomerRequests(id: string) {
  return useQuery({
    queryKey: [...recordKey, "mine", "one", id, "requests"],
    queryFn: async ({ signal }) =>
      (await whole(api.GET("/api/departures/{id}/requests", { params: { path: { id } }, signal }))).data,
  });
}

export function useMemberDepartures(page: number, enabled: boolean) {
  return useQuery({
    queryKey: [...recordKey, "members", "list", page],
    enabled,
    queryFn: ({ signal }) =>
      whole(api.GET("/api/member-departures", { params: { query: { page, per_page: departuresPerPage } }, signal })),
    placeholderData: keepPreviousData,
  });
}

export function useMemberDeparture(id: string, enabled: boolean) {
  return useQuery({
    queryKey: [...recordKey, "members", "one", id],
    enabled,
    queryFn: ({ signal }) => whole(api.GET("/api/member-departures/{id}", { params: { path: { id } }, signal })),
  });
}

// Never a query: the number would stay in its key, in the cache.
export const searchDepartedCustomers = async ({ number, name }: SearchedCustomer) =>
  (await whole(api.POST("/api/member-departures/search", { body: { number, name: name || undefined } }))).data;

export const recordCustomerRequest = (
  { departure_id: id, contact_id }: FoundCustomer,
  body: NewCustomerRequest,
) => done(api.POST("/api/member-departures/{id}/customers/{contact_id}/requests", { params: { path: { id, contact_id } }, body }));

// Neither is this one, for the same reason.
export const searchKnownCustomers = async (id: string, number: string) =>
  (await whole(api.POST("/api/departures/{id}/customers/search", { params: { path: { id } }, body: { number } }))).data;

export const recordBrokerRequest = (id: string, contact_id: string, { kind, note }: NewCustomerRequest) =>
  done(api.POST("/api/departures/{id}/customers/{contact_id}/requests", { params: { path: { id, contact_id } }, body: { kind, note } }));

// What who left recorded for a customer, still without an answer.
export function useBrokerRequests(enabled: boolean) {
  return useQuery({
    queryKey: [...recordKey, "members", "broker-requests"],
    enabled,
    queryFn: async ({ signal }) => (await whole(api.GET("/api/broker-requests", { signal }))).data,
  });
}

// Who left and is not erased yet: what leaves of the properties has to be confirmed again, or a copy comes first.
export function useErasuresToConfirm(enabled: boolean) {
  return useQuery({
    queryKey: erasuresToConfirmKey,
    enabled,
    queryFn: ({ signal }) => whole(api.GET("/api/member-departures/erasures-to-confirm", { signal })),
  });
}

export function useBrokerRequestWrites() {
  const queryClient = useQueryClient();
  return {
    // A yes about a held customer also opens a request to erase, and the notices are read again.
    reload: () => queryClient.invalidateQueries({ queryKey: ["customers"] }),
    answer: (id: string, body: Schemas["AnswerBrokerRequestBody"]) =>
      done(api.POST("/api/broker-requests/{id}/answer", { params: { path: { id } }, body })),
  };
}

export function useMemberDepartureWrites(id: string) {
  const queryClient = useQueryClient();
  const path = (deal_id: string) => ({ params: { path: { id, deal_id } } });
  // Início counts there what waits in Quem saiu.
  const readNotices = () => void queryClient.invalidateQueries({ queryKey: ["customers", "owner-notices"] });
  return {
    reload: () => {
      readNotices();
      return queryClient.invalidateQueries({ queryKey: [...recordKey, "members"] });
    },
    // What the deal has now, also when another person changed it a moment ago.
    async rereadCommission(dealId: string) {
      const queryKey = [...recordKey, "members", "one", id];
      readNotices();
      void queryClient.invalidateQueries({ queryKey: [...recordKey, "members", "list"] });
      await queryClient.refetchQueries({ queryKey }, { throwOnError: true });
      const read = queryClient.getQueryData<{ deals: SettledDeal[] }>(queryKey);
      return read?.deals.find(({ deal_id }) => deal_id === dealId)?.commission;
    },
    recordCommission: (dealId: string, body: Schemas["RecordCommissionBody"]) =>
      done(api.POST("/api/member-departures/{id}/deals/{deal_id}/commission", { ...path(dealId), body })),
    answerContest: (dealId: string, body: Schemas["AnswerContestBody"]) =>
      done(api.POST("/api/member-departures/{id}/deals/{deal_id}/contest-answer", { ...path(dealId), body })),
  };
}

export function useMyDepartureWrites(id: string) {
  const queryClient = useQueryClient();
  const path = (deal_id: string) => ({ params: { path: { id, deal_id } } });
  return {
    reload: () => queryClient.invalidateQueries({ queryKey: mineKey }),
    answerCommission: (dealId: string, body: Schemas["AnswerCommissionBody"]) =>
      done(api.POST("/api/departures/{id}/deals/{deal_id}/commission-answer", { ...path(dealId), body })),
    answerRequest: async (request_id: string, body: Schemas["AnswerCustomerRequestBody"]) => {
      const { data, error, response } = await api.POST("/api/departures/{id}/requests/{request_id}/answer", {
        params: { path: { id, request_id } },
        body,
      });
      if (!response.ok) throw new ApiError(response, error);
      return data?.data;
    },
    contest: (dealId: string, body: Schemas["ContestSettlementBody"]) =>
      done(api.POST("/api/departures/{id}/deals/{deal_id}/contest", { ...path(dealId), body })),
  };
}
