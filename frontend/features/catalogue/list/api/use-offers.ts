import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { paths } from "@/lib/api/schema";
import { catalogueKey } from "../../shared/api/use-catalogue";
import type { City } from "../../shared/text";

export type OfferQuery = paths["/api/catalogue/offers"]["get"]["parameters"]["query"];

export const offersPerPage = 12;

// Each reading of a page is one of the 40 that the account has in the day: coming back to the window or from a property
// spends none.
const kept = 15 * 60_000;
const spareReadings = { staleTime: kept, gcTime: kept, refetchOnWindowFocus: false, refetchOnReconnect: false };

export const useCities = () =>
  useQuery({
    queryKey: [...catalogueKey, "places"],
    queryFn: ({ signal }) => answer(api.GET("/api/catalogue/places", { signal })),
    ...spareReadings,
  });

export const useCityOptions = (city: City | null) =>
  useQuery({
    queryKey: [...catalogueKey, "places", city],
    queryFn: ({ signal }) =>
      answer(api.GET("/api/catalogue/places", { params: { query: { state: city?.state, city: city?.name } }, signal })),
    enabled: city !== null,
    ...spareReadings,
  });

export const useOffers = (query: OfferQuery | null) =>
  useQuery({
    queryKey: [...catalogueKey, "offers", query],
    queryFn: async ({ signal }) => {
      if (!query) throw new Error("No city to ask for.");
      const { data, error, response } = await api.GET("/api/catalogue/offers", { params: { query }, signal });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    enabled: query !== null,
    placeholderData: keepPreviousData,
    ...spareReadings,
  });
