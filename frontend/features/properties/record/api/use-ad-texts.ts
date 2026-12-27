import { useQuery, useQueryClient } from "@tanstack/react-query";
import { rereadOverviewIfRefused } from "@/components/shared/property-overview";
import { readAgain } from "@/components/shared/read-again";
import { answer } from "@/lib/api/answer";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { propertyKey } from "../../shared/api/use-properties";

type Schemas = components["schemas"];

export type AdTexts = Schemas["PropertyAdTextsDto"];
export type AdText = Schemas["PropertyAdTextDto"];
export type AdChannel = Schemas["PropertyAdChannelDto"];

// Under the key of the property: a change of it also changes what the API says of its texts.
const adTextsKey = (id: string) => [...propertyKey(id), "ad-texts"];

export function useAdTexts(id: string) {
  return useQuery({
    queryKey: adTextsKey(id),
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}/ad-texts", { params: { path: { id } }, signal })),
  });
}

export function useAdTextWrites(id: string) {
  const queryClient = useQueryClient();
  const queryKey = adTextsKey(id);
  return {
    async save(channel: AdChannel, body: Schemas["SavePropertyAdTextBody"]) {
      const request = answer(api.PUT("/api/properties/{id}/ad-texts/{channel}", { params: { path: { id, channel } }, body }));
      const texts = await rereadOverviewIfRefused(queryClient, id, request);
      await queryClient.cancelQueries({ queryKey, exact: true });
      queryClient.setQueryData<AdTexts>(queryKey, texts);
      return texts;
    },
    reload: () => readAgain<AdTexts>(queryClient, queryKey),
  };
}
