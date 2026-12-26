import { useEffect } from "react";
import { useInfiniteQuery, useQueryClient } from "@tanstack/react-query";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { removedOrGone } from "@/components/shared/lost-write";
import { joinPages, pages, readWhole, wholePage } from "@/features/customers/shared/api/pages";
import { requirePlace } from "@/features/customers/shared/api/require-place";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { useCanSeeDocuments } from "@/features/customers/shared/components/identity-fields";
import type { SaveActivity } from "@/features/customers/shared/components/activity-sheet";
import type { TimelineEntry } from "@/features/customers/shared/components/timeline";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type Deal = Schemas["DealCardDto"];

export type ContactProperty = Schemas["PropertySummaryDto"];

export type ContactRental = Schemas["ContactRentalDto"] & { id: string };

const dealsPerPage = 10;

async function settle(request: Promise<{ response: Response; error?: Schemas["ErrorBody"] }>) {
  const { response, error } = await request;
  if (!response.ok) throw new ApiError(response, error);
}

export function useContactDeals(contactId: string) {
  return useInfiniteQuery({
    queryKey: ["customers", "contact-deals", contactId],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/deals", {
        params: { query: { contact_id: contactId, page: pageParam, per_page: dealsPerPage } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });
}

// A reading that is turned off keeps what it already has, and the page that is open is not one of those left behind.
// Called after the reading: before it is turned off, resetting would ask again.
function useForgetWithout(isAllowed: boolean, area: string) {
  const queryClient = useQueryClient();
  useEffect(() => {
    if (!isAllowed) void queryClient.resetQueries({ queryKey: ["customers", area] });
  }, [area, isAllowed, queryClient]);
}

export function useContactProperties(contactId: string) {
  const { canRead } = usePropertyAccess();
  const query = useInfiniteQuery({
    queryKey: ["customers", "contact-properties", contactId],
    enabled: canRead,
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/of-owner/{contact_id}", {
        params: { path: { contact_id: contactId }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });
  useForgetWithout(canRead, "contact-properties");
  return query;
}

// Where the customer is a landlord, a tenant or a guarantor.
export function useContactRentals(contactId: string) {
  const { canRead } = usePropertyAccess();
  const isAllowed = useCanSeeDocuments() && canRead;
  const query = useInfiniteQuery({
    queryKey: ["customers", "contact-rentals", contactId],
    enabled: isAllowed,
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/rentals-of/{contact_id}", {
        params: { path: { contact_id: contactId }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return { ...data, data: data.data.map((rental): ContactRental => ({ ...rental, id: rental.rental_id })) };
    },
    ...pages,
    select: joinPages,
  });
  useForgetWithout(isAllowed, "contact-rentals");
  return query;
}

export function useContactConsents(contactId: string) {
  return useInfiniteQuery({
    queryKey: ["customers", "contact-consents", contactId],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/{id}/consents", {
        params: { path: { id: contactId }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      // The API gives no id: the instant is what tells one submission from another.
      return { ...data, data: data.data.map((consent) => ({ ...consent, id: consent.accepted_at })) };
    },
    ...pages,
    select: joinPages,
  });
}

const latestShown = 3;

// The last contacts registered by hand. Under the key of the timeline: whatever reads it again reads these too.
export function useLatestContacts(contactId: string) {
  return useInfiniteQuery({
    ...keptForReturn,
    queryKey: ["customers", "timeline", "contact", contactId, "latest"],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/{id}/timeline", {
        params: { path: { id: contactId }, query: { page: pageParam, per_page: latestShown, type: "record" } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    // Never more than these: the rest is in the whole timeline.
    getNextPageParam: () => undefined,
    select: joinPages,
  });
}

export function useContactTimeline(contactId: string) {
  const queryClient = useQueryClient();
  const queryKey = ["customers", "timeline", "contact", contactId];
  const query = useInfiniteQuery({
    ...keptForReturn,
    queryKey,
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/contacts/{id}/timeline", {
        params: { path: { id: contactId }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });

  async function write(request: Promise<void>) {
    try {
      await request;
    } catch (error) {
      // It may have been saved: the timeline shows whether it was.
      if (error instanceof Error && isUnconfirmed(error)) void queryClient.invalidateQueries({ queryKey });
      throw error;
    }
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey: [, area] }) => area !== "timeline",
    });
    await queryClient.invalidateQueries({ queryKey });
  }

  return {
    query,
    register: (body: Parameters<SaveActivity>[0], action_id: string) =>
      write(settle(api.POST("/api/activities", { body: { ...body, contact_id: contactId, action_id } }))),
    update: (id: string, body: Parameters<SaveActivity>[0] & { version: number }) =>
      write(settle(api.PUT("/api/activities/{id}", { params: { path: { id } }, body }))),
    remove: (id: string, { deal }: TimelineEntry) =>
      write(
        removedOrGone(settle(api.DELETE("/api/activities/{id}", { params: { path: { id } } })), id, async (signal) => {
          const entries = await readWhole(async (page) => {
            const { data, error, response } = await api.GET("/api/contacts/{id}/timeline", {
              params: { path: { id: contactId }, query: { page, per_page: wholePage, type: "record" } },
              signal,
            });
            if (!data) throw new ApiError(response, error);
            return data;
          });
          await requirePlace({ deal_id: deal?.id }, signal);
          return entries;
        }),
      ),
  };
}
