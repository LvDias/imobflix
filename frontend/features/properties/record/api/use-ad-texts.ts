import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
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

// A text starts from the property on the screen. When its data is not what it was for the API, it is read again too.
function withItsProperty(queryClient: QueryClient, id: string, texts: AdTexts) {
  const before = queryClient.getQueryData<AdTexts>(adTextsKey(id));
  if (before && before.source_hash !== texts.source_hash) {
    void queryClient.invalidateQueries({ queryKey: propertyKey(id), exact: true }, { cancelRefetch: false });
  }
  return texts;
}

export function useAdTexts(id: string) {
  return useQuery({
    queryKey: adTextsKey(id),
    queryFn: async ({ signal, client }) =>
      withItsProperty(client, id, await answer(api.GET("/api/properties/{id}/ad-texts", { params: { path: { id } }, signal }))),
  });
}

export function useAdTextWrites(id: string) {
  const queryClient = useQueryClient();
  const queryKey = adTextsKey(id);
  async function keep(request: Promise<AdTexts>) {
    const texts = await rereadOverviewIfRefused(queryClient, id, request);
    await queryClient.cancelQueries({ queryKey, exact: true });
    queryClient.setQueryData<AdTexts>(queryKey, withItsProperty(queryClient, id, texts));
    return texts;
  }
  return {
    save: (channel: AdChannel, body: Schemas["SavePropertyAdTextBody"]) =>
      keep(answer(api.PUT("/api/properties/{id}/ad-texts/{channel}", { params: { path: { id, channel } }, body }))),
    async remove(channel: AdChannel, version: number) {
      const params = { path: { id, channel }, query: { version } };
      try {
        await keep(answer(api.DELETE("/api/properties/{id}/ad-texts/{channel}", { params })));
      } catch (error) {
        // Changed by somebody else, gone, or removed without an answer. The texts are under the key of the property.
        void queryClient.invalidateQueries({ queryKey: propertyKey(id) });
        throw error;
      }
    },
    reload: () => readAgain<AdTexts>(queryClient, queryKey),
  };
}
