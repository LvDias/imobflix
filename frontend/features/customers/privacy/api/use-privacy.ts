import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { readSoon } from "@/components/shared/as-asked";
import { answer } from "@/features/customers/shared/api/answer";
import { erasedIds } from "@/features/customers/shared/api/use-erasures";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type Contact = Schemas["ContactDto"];
export type Compared = { contact: Contact; deals: number };
export type DifferentField = Schemas["RevealableFieldDto"];
export type DealLink = Schemas["DealLinkDto"];
export type AnonymizationPreview = Schemas["AnonymizationPreviewDto"];
export type Retention = { closed_on: string; allowed_on: string; as_owner: boolean; of_rental: boolean };

async function readCompared(id: string, signal: AbortSignal): Promise<Compared> {
  const [contact, deals] = await Promise.all([
    answer(api.GET("/api/contacts/{id}", { params: { path: { id } }, signal })),
    api.GET("/api/deals", { params: { query: { contact_id: id, per_page: 1 } }, signal }),
  ]);
  if (!deals.data) throw new ApiError(deals.response, deals.error);
  return { contact, deals: deals.data.meta.total };
}

export function useComparison(id: string, otherId: string) {
  const canSeeDocuments = useCanSeeDocuments();
  return useQuery({
    queryKey: ["customers", "merge-comparison", id, otherId],
    queryFn: async ({ signal }): Promise<{ compared: [Compared, Compared]; different?: DifferentField[] }> => {
      const compared = await Promise.all([readCompared(id, signal), readCompared(otherId, signal)]);
      const [{ contact }, { contact: other }] = compared;
      // Two origins never merge, and only who reads documents may compare them.
      if (!canSeeDocuments || contact.origin?.owner_id !== other.origin?.owner_id) return { compared };
      const { different } = await answer(
        api.POST("/api/contacts/{id}/merge-comparison", {
          params: { path: { id } },
          body: { version: contact.version, other_id: otherId, other_version: other.version },
          signal,
        }),
      );
      return { compared, different };
    },
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
    gcTime: 0,
  });
}

// Read now, out of the cache. Undefined when nobody knows.
export async function isThere(id: string) {
  try {
    await readSoon((signal) => answer(api.GET("/api/contacts/{id}", { params: { path: { id } }, signal })));
    return true;
  } catch (error) {
    return error instanceof ApiError && error.status === 404 ? false : undefined;
  }
}

export async function mergeContacts(kept: Contact, discarded: Contact): Promise<{ oppositeIn?: DealLink }> {
  const { data, error, response } = await api.POST("/api/contacts/{id}/merge", {
    params: { path: { id: kept.id } },
    body: { version: kept.version, other_id: discarded.id, other_version: discarded.version },
  });
  if (data) return {};
  if (error && "deal" in error.error && error.error.deal) return { oppositeIn: error.error.deal };
  throw new ApiError(response, error);
}

export const exportContact = (id: string, signal: AbortSignal) =>
  answer(api.POST("/api/contacts/{id}/exports", { params: { path: { id } }, signal }));

export type RemovedContact = Schemas["RemovedContactDto"];
export const removedPerPage = 20;
export const removedKey = ["customers", "removed"];

export function useRemovedContacts(text: string, page: number, enabled: boolean) {
  return useQuery({
    queryKey: [...removedKey, text, page],
    enabled,
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/removed", {
        params: { query: { text: text || undefined, page, per_page: removedPerPage } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
    // A search names somebody who may ask to be forgotten.
    gcTime: text ? 0 : undefined,
  });
}

export type ArrivedFrom = Schemas["ArrivedFromDto"];

// The customer asked the agency too: it receives a request of who left, and decides.
export async function askAgencyToErase({ departure_id: id, contact_id }: ArrivedFrom) {
  const { error, response } = await api.POST("/api/departures/{id}/customers/{contact_id}/requests", {
    params: { path: { id, contact_id } },
    body: { kind: "erasure" },
  });
  if (!response.ok) throw new ApiError(response, error);
}

// `shown` is the preview on the screen: the API refuses to erase what was not in it.
export async function anonymizeContact(
  id: string,
  name: string,
  shown: AnonymizationPreview,
): Promise<{ retention?: Retention }> {
  const { error, response } = await api.POST("/api/contacts/{id}/anonymize", {
    params: { path: { id } },
    body: { name, ...erasedIds(shown) },
  });
  if (response.ok) return {};
  const detail = error?.error;
  if (detail && "closed_on" in detail && detail.closed_on && detail.allowed_on) {
    const { closed_on, allowed_on, as_owner, of_rental } = detail;
    return { retention: { closed_on, allowed_on, as_owner: as_owner === true, of_rental: of_rental === true } };
  }
  throw new ApiError(response, error);
}

export type RestorationPreview = Schemas["RestorationPreviewDto"];

export function useRestorationPreview(id: string) {
  return useQuery({
    queryKey: ["customers", "restoration", id],
    queryFn: ({ signal }) => answer(api.GET("/api/contacts/{id}/restoration", { params: { path: { id } }, signal })),
    gcTime: 0,
  });
}

export async function restoreContact(id: string) {
  const { error, response } = await api.POST("/api/contacts/{id}/restoration", { params: { path: { id } } });
  if (!response.ok) throw new ApiError(response, error);
}
