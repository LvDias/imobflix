import { useQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { catalogueKey, noticesKey, requestsKey } from "../../shared/api/use-catalogue";
import type { FullAddress } from "../../shared/text";

type Schemas = components["schemas"];
export type ReceivedRequest = Schemas["ReceivedAddressRequestDto"];
export type SentRequest = Schemas["SentAddressRequestDto"];
export type Situation = "open" | "released" | "closed" | "all";

type Query = { page: number; situation?: Exclude<Situation, "all"> };

export const requestsPerPage = 20;

async function readReceived(query: Query, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/catalogue/requests/received", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

async function readSent(query: Query, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/catalogue/requests/sent", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

// Without a choice, the ones that wait, and all of them when none does. The answer says which.
async function readShown<Page extends { meta: Schemas["PageMeta"] }>(
  read: (query: Query) => Promise<Page>,
  chosen: Situation | null,
  page: number,
): Promise<Page & { situation: Situation }> {
  const situation = chosen ?? "open";
  const found = await read(situation === "all" ? { page } : { page, situation });
  if (chosen || found.meta.total > 0) return { ...found, situation };
  return { ...(await read({ page })), situation: "all" };
}

export const useReceivedRequests = (chosen: Situation | null, page: number) =>
  useQuery({
    queryKey: [...requestsKey, "received", chosen, page],
    queryFn: ({ signal }) => readShown((query) => readReceived(query, signal), chosen, page),
  });

export const useSentRequests = (chosen: Situation | null, page: number) =>
  useQuery({
    queryKey: [...requestsKey, "sent", chosen, page],
    queryFn: ({ signal }) => readShown((query) => readSent(query, signal), chosen, page),
  });

// Only what the other broker will read of the property, and only while the sheet is open.
export const useOwnAddress = (propertyId: string) =>
  useQuery({
    queryKey: [...catalogueKey, "own-address", propertyId],
    queryFn: async ({ signal }): Promise<FullAddress> => {
      const property = await answer(api.GET("/api/properties/{id}", { params: { path: { id: propertyId } }, signal }));
      const { block, city, complement, condominium_name, district, floor, number, state, street, unit, zip_code } = property;
      return { block, city, complement, condominium_name, district, floor, state, street, street_number: number, unit, zip_code };
    },
    gcTime: 0,
  });

export function useRequestWrites() {
  const client = useQueryClient();
  const of = (id: string) => ({ params: { path: { id } } });
  return {
    release: (id: string, body: Schemas["ReleaseCatalogueAddressBody"]) =>
      answer(api.POST("/api/catalogue/requests/{id}/release", { ...of(id), body })),
    refuse: ({ id, version }: ReceivedRequest) =>
      answer(api.POST("/api/catalogue/requests/{id}/refuse", { ...of(id), body: { version } })),
    end: ({ id, version }: ReceivedRequest) =>
      answer(api.POST("/api/catalogue/requests/{id}/end", { ...of(id), body: { version } })),
    withdraw: ({ id, version }: SentRequest) =>
      answer(api.POST("/api/catalogue/requests/{id}/withdraw", { ...of(id), body: { version } })),
    // Never the whole catalogue: each page of its list counts for the limit of the day.
    reload: () =>
      Promise.all([requestsKey, noticesKey, [...catalogueKey, "offer"]].map((queryKey) => client.invalidateQueries({ queryKey }))),
  };
}
