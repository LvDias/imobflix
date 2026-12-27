import { useQuery, useQueryClient } from "@tanstack/react-query";
import { readAgain } from "@/components/shared/read-again";
import { answer } from "@/lib/api/answer";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { changedByOffer, deskDraftKey, offerKey } from "@/lib/catalogue-keys";
import { useCurrentUser } from "@/lib/session";
import { hasPage, type DeskDraft, type DeskRow } from "./holds";
import type { renewsPhotos } from "./use-seen-photos";

type Schemas = components["schemas"];
export type OfferChange = Omit<Schemas["SaveCatalogueOfferBody"], "version">;

const changed = [...changedByOffer, ["my-site"], ["properties"]];

export function useMayOffer() {
  const { data: user } = useCurrentUser();
  return Boolean(user?.catalogue_enabled && user.workspace?.permissions.includes("workspace:write"));
}

// Each reading is written in the audit, so it is read when the sheet opens, and not at each return to the window.
// `renewal`: while its photos are on the screen, also for their addresses.
export const useDeskDraft = (id: string, renewal?: typeof renewsPhotos) =>
  useQuery({
    queryKey: deskDraftKey(id),
    queryFn: ({ signal }) =>
      answer(api.GET("/api/catalogue/desk/{property_id}", { params: { path: { property_id: id } }, signal })),
    staleTime: Infinity,
    gcTime: 0,
    ...renewal,
  });

// Of one that is there already: the page says since when, and the draft does not.
export function useOfferedOn(draft: DeskDraft) {
  const id = draft.offer_id ?? "";
  return useQuery({
    queryKey: offerKey(id),
    queryFn: ({ signal }) => answer(api.GET("/api/catalogue/offers/{offer_id}", { params: { path: { offer_id: id } }, signal })),
    enabled: hasPage(draft),
  }).data?.offered_on;
}

export function useDeskWrites() {
  const client = useQueryClient();

  // Also after a refusal or a lost answer: what is on the screen has to say how it is now.
  async function thenRead<Saved>(request: Promise<Saved>) {
    try {
      return await request;
    } finally {
      for (const queryKey of changed) {
        void client.invalidateQueries({ queryKey, predicate: (query) => !query.queryKey.includes("draft") });
      }
    }
  }

  return {
    save: (id: string, version: number, change: OfferChange) =>
      thenRead(
        answer(
          api.PUT("/api/catalogue/desk/{property_id}", { params: { path: { property_id: id } }, body: { ...change, version } }),
        ),
      ),
    takeOut: ({ property_id, version }: DeskRow) =>
      thenRead(
        answer(api.DELETE("/api/catalogue/desk/{property_id}", { params: { path: { property_id }, query: { version } } })),
      ),
    confirmAll: (rows: DeskRow[]) =>
      thenRead(
        answer(
          api.POST("/api/catalogue/desk/confirm", {
            body: { offers: rows.map(({ property_id, version }) => ({ property_id, version })) },
          }),
        ),
      ),
    confirmReaders: (id: string, version: number, readers: Schemas["CatalogueCreciBody"][]) =>
      thenRead(
        answer(
          api.POST("/api/catalogue/desk/{property_id}/confirm", {
            params: { path: { property_id: id } },
            body: { version, readers },
          }),
        ),
      ),
    findBroker: (body: Schemas["CatalogueCreciBody"]) => answer(api.POST("/api/catalogue/brokers/search", { body })),
    reloadDraft: (id: string) => readAgain<DeskDraft>(client, deskDraftKey(id)),
  };
}
