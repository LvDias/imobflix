import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answer } from "./answer";
import { useOwnershipWrites } from "./use-ownership";

type Schemas = components["schemas"];

export type OwnershipRequest = Schemas["OwnershipRequestDto"];
export type RequestStatus = Schemas["RequestStatusDto"];
type Contact = Schemas["ContactDto"];

export const requestsPerPage = 20;

export function useOwnershipRequests(status: RequestStatus | undefined, page: number, enabled: boolean) {
  return useQuery({
    queryKey: ["customers", "ownership-requests", status, page],
    enabled,
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/ownership-requests", {
        params: { query: { status, page, per_page: requestsPerPage } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
  });
}

const refusePath = "/api/ownership-requests/{id}/refuse";
const cancelPath = "/api/ownership-requests/{id}/cancel";

export function useRequestWrites(contactId: string) {
  const queryClient = useQueryClient();
  const { readAgain } = useOwnershipWrites();

  async function end(path: typeof refusePath | typeof cancelPath, id: string) {
    const { error, response } = await api.POST(path, { params: { path: { id } } });
    if (!response.ok) throw new ApiError(response, error);
    const queryKey = ["customers", "contact", contactId];
    await queryClient.cancelQueries({ queryKey });
    queryClient.setQueryData<Contact>(
      queryKey,
      (contact) =>
        contact?.origin ? { ...contact, origin: { ...contact.origin, open_request: null } } : contact,
    );
    void readAgain(contactId);
  }

  return {
    readAgain: () => readAgain(contactId),
    async ask(reason: string) {
      await answer(
        api.POST("/api/contacts/{id}/ownership-requests", {
          params: { path: { id: contactId } },
          body: { reason: reason || null },
        }),
      );
      await readAgain(contactId);
    },
    refuse: (id: string) => end(refusePath, id),
    cancel: (id: string) => end(cancelPath, id),
  };
}
