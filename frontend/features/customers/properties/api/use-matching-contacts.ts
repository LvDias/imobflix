import { useInfiniteQuery } from "@tanstack/react-query";
import { joinPages, pages } from "@/features/customers/shared/api/pages";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type MatchingContact = components["schemas"]["MatchingContactDto"] & { id: string };

// By the version too: a price or a status changed in the same page brings other customers.
export function useMatchingContacts({ id, version }: { id: string; version?: number }) {
  return useInfiniteQuery({
    queryKey: ["customers", "matching-contacts", id, version],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/{id}/matching-contacts", {
        params: { path: { id }, query: { page: pageParam, per_page: 10 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return { ...data, data: data.data.map((contact): MatchingContact => ({ ...contact, id: contact.contact_id })) };
    },
    ...pages,
    select: (read) => ({ ...joinPages(read), isAvailable: read.pages.at(-1)?.is_available ?? false }),
  });
}
