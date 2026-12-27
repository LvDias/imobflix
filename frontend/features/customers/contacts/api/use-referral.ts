import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { rereadOverviewIfRefused } from "@/components/shared/property-overview";
import { readAgain, rereadAfter } from "@/components/shared/read-again";
import { joinPages, pages } from "@/features/customers/shared/api/pages";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

// Only the referral of a property says that who referred was anonymized.
export type Referral = Schemas["ReferralDetailsDto"] & { referrer: { is_anonymized?: boolean } };
type ShownReferral = { details?: Referral | null };
export type ReferralState = Schemas["ReferralStateDto"];
export type MadeReferral = Schemas["MadeReferralDto"] & { id: string };

export type ReferredProperty = Schemas["ReferredPropertyDto"] & { id: string };

// What was referred. The state comes from the property, so another version of it reads the referral again.
export type Referred = { kind: "contact"; id: string } | { kind: "property"; id: string; version: number };

const referralKey = (referred: Referred) =>
  referred.kind === "contact"
    ? ["customers", "referral", referred.id]
    : ["customers", "property-referral", referred.id, referred.version];

type Params = { path: { id: string } };

const requests = {
  contact: {
    read: (params: Params, signal?: AbortSignal) => api.GET("/api/contacts/{id}/referral", { params, signal }),
    save: (params: Params, body: Schemas["SaveReferralBody"]) => api.PUT("/api/contacts/{id}/referral", { params, body }),
    remove: (params: Params, body: Schemas["RemoveReferralBody"]) =>
      api.POST("/api/contacts/{id}/referral/remove", { params, body }),
    setValidity: (params: Params, body: Schemas["SetReferralValidityBody"]) =>
      api.PUT("/api/contacts/{id}/referral/validity", { params, body }),
  },
  property: {
    read: (params: Params, signal?: AbortSignal) => api.GET("/api/properties/{id}/referral", { params, signal }),
    save: (params: Params, body: Schemas["SaveReferralBody"]) =>
      api.PUT("/api/properties/{id}/referral", { params, body }),
    remove: (params: Params, body: Schemas["RemoveReferralBody"]) =>
      api.POST("/api/properties/{id}/referral/remove", { params, body }),
    setValidity: (params: Params, body: Schemas["SetReferralValidityBody"]) =>
      api.PUT("/api/properties/{id}/referral/validity", { params, body }),
  },
};

async function readReferral({ kind, id }: Referred, signal?: AbortSignal): Promise<ShownReferral | null> {
  const { data, error, response } = await requests[kind].read({ path: { id } }, signal);
  if (!data) throw new ApiError(response, error);
  return data.data ?? null;
}

export function useReferral(referred: Referred) {
  return useQuery({
    ...keptForReturn,
    queryKey: referralKey(referred),
    queryFn: ({ signal }) => readReferral(referred, signal),
    placeholderData: referred.kind === "property" ? keepPreviousData : undefined,
  });
}

export function useMadeReferrals(contactId: string) {
  return useInfiniteQuery({
    queryKey: ["customers", "referrals-made", contactId],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/{id}/referrals-made", {
        params: { path: { id: contactId }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return { ...data, data: data.data.map((made): MadeReferral => ({ ...made, id: made.contact_id })) };
    },
    ...pages,
    select: (read) => ({ ...joinPages(read), succeeded: read.pages.at(-1)?.succeeded ?? 0 }),
  });
}

export function useReferredProperties(contactId: string) {
  return useInfiniteQuery({
    queryKey: ["customers", "referred-properties", contactId],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/referred-by/{contact_id}", {
        params: { path: { contact_id: contactId }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return { ...data, data: data.data.map((made): ReferredProperty => ({ ...made, id: made.property_id })) };
    },
    ...pages,
    select: (read) => ({ ...joinPages(read), succeeded: read.pages.at(-1)?.succeeded ?? 0 }),
  });
}

export function useReferralWrites(referred: Referred) {
  const queryClient = useQueryClient();
  const queryKey = referralKey(referred);
  const { kind, id } = referred;
  const params = { path: { id } };

  async function settle(request: Promise<{ response: Response; error?: Schemas["ErrorBody"] }>) {
    const answered = request.then(({ response, error }) => {
      if (!response.ok) throw new ApiError(response, error);
    });
    await (kind === "property" ? rereadOverviewIfRefused(queryClient, id, answered) : answered);
    // The history of the property says that it changed.
    if (kind === "property") void queryClient.invalidateQueries({ queryKey: ["properties"] });
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey: [, area] }) => area !== queryKey[1],
    });
    await rereadAfter(() => queryClient.invalidateQueries({ queryKey }));
  }

  return {
    save: (body: Schemas["SaveReferralBody"]) =>
      settle(requests[kind].save(params, body)),
    remove: (body: Schemas["RemoveReferralBody"]) =>
      settle(requests[kind].remove(params, body)),
    setValidity: (body: Schemas["SetReferralValidityBody"]) =>
      settle(requests[kind].setValidity(params, body)),
    reload: () => readAgain<ShownReferral | null>(queryClient, queryKey),
  };
}
