import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { readAgain, rereadAfter } from "@/components/shared/read-again";
import { joinPages, pages } from "@/features/customers/shared/api/pages";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type Referral = Schemas["ReferralDetailsDto"];
export type ReferralState = Schemas["ReferralStateDto"];
export type MadeReferral = Schemas["MadeReferralDto"] & { id: string };

const referralKey = (contactId: string) => ["customers", "referral", contactId];

async function readReferral(contactId: string, signal?: AbortSignal) {
  const { data, error, response } = await api.GET("/api/contacts/{id}/referral", {
    params: { path: { id: contactId } },
    signal,
  });
  if (!data) throw new ApiError(response, error);
  return data.data ?? null;
}

export function useReferral(contactId: string) {
  return useQuery({
    ...keptForReturn,
    queryKey: referralKey(contactId),
    queryFn: ({ signal }) => readReferral(contactId, signal),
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

export function useReferralWrites(contactId: string) {
  const queryClient = useQueryClient();
  const queryKey = referralKey(contactId);
  const path = { id: contactId };

  async function settle(request: Promise<{ response: Response; error?: Schemas["ErrorBody"] }>) {
    const { response, error } = await request;
    if (!response.ok) throw new ApiError(response, error);
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey: [, area] }) => area !== "referral",
    });
    await rereadAfter(() => queryClient.invalidateQueries({ queryKey }));
  }

  return {
    save: (body: Schemas["SaveReferralBody"]) =>
      settle(api.PUT("/api/contacts/{id}/referral", { params: { path }, body })),
    remove: (body: Schemas["RemoveReferralBody"]) =>
      settle(api.POST("/api/contacts/{id}/referral/remove", { params: { path }, body })),
    setValidity: (body: Schemas["SetReferralValidityBody"]) =>
      settle(api.PUT("/api/contacts/{id}/referral/validity", { params: { path }, body })),
    reload: () => readAgain<Schemas["ReferralDto"] | null>(queryClient, queryKey),
  };
}
