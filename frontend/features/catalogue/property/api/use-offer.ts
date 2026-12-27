import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { rereadAfter } from "@/components/shared/read-again";
import { answer } from "@/lib/api/answer";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { noticesKey, offerKey, requestsKey } from "../../shared/api/use-catalogue";

type Schemas = components["schemas"];
export type Offer = Schemas["CatalogueOfferDto"];
export type SentRequest = Schemas["SentAddressRequestDto"];
export type Reason = Schemas["AddressRequestReasonDto"];

export const useOffer = (id: string, enabled: boolean) =>
  useQuery({
    queryKey: offerKey(id),
    queryFn: ({ signal }) => answer(api.GET("/api/catalogue/offers/{offer_id}", { params: { path: { offer_id: id } }, signal })),
    enabled,
  });

export function useRequestWrites(offerId: string) {
  const queryClient = useQueryClient();
  const queryKey = offerKey(offerId);
  const reread = () => queryClient.invalidateQueries({ queryKey });
  const settled = {
    onSuccess: (request: SentRequest) => {
      queryClient.setQueryData<Offer>(queryKey, (offer) => offer && { ...offer, request });
      void queryClient.invalidateQueries({ queryKey: requestsKey });
      void queryClient.invalidateQueries({ queryKey: noticesKey });
    },
    // It may have left the catalogue, or be answered already: the page says so by itself.
    onError: (error: Error) => rereadAfter(reread, error),
  };
  const ask = useMutation({
    mutationFn: (body: Schemas["AskForCatalogueAddressBody"]) =>
      answer(api.POST("/api/catalogue/offers/{offer_id}/requests", { params: { path: { offer_id: offerId } }, body })),
    ...settled,
  });
  const withdraw = useMutation({
    mutationFn: ({ id, version }: SentRequest) =>
      answer(api.POST("/api/catalogue/requests/{id}/withdraw", { params: { path: { id } }, body: { version } })),
    ...settled,
  });
  return { ask, withdraw, reread };
}

// Never a query: the address of a home is kept only while it is on the screen, and in nothing that outlives it.
export const useReleasedAddress = (requestId: string, onRefused: () => Promise<unknown>) =>
  useMutation({
    networkMode: "always",
    gcTime: 0,
    mutationFn: () => answer(api.POST("/api/catalogue/requests/{id}/address", { params: { path: { id: requestId } } })),
    onError: (error) => rereadAfter(onRefused, error),
  });
