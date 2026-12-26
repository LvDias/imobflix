import { useQuery, useQueryClient } from "@tanstack/react-query";
import { readBefore } from "@/components/shared/read-again";
import { refusalOf } from "@/components/shared/use-refused-record";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answer } from "./answer";
import { useOwnershipWrites, useReadsInAgency } from "./use-ownership";

type Schemas = components["schemas"];

export type OwnershipRequest = Schemas["OwnershipRequestDto"];
export type RequestStatus = Schemas["RequestStatusDto"];
type Contact = Schemas["ContactDto"];
type Refusal = ConstructorParameters<typeof ApiError>[1];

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

// The open requests that wait for the answer of the reader.
export function useRequestsToAnswer() {
  return useQuery({
    queryKey: ["customers", "ownership-requests", "to-answer"],
    enabled: useReadsInAgency(),
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/ownership-requests", {
        params: { query: { answerable: true, per_page: 5 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
  });
}

export type RequestAction = "accept" | "refuse" | "cancel";

export function useRequestWrites(contactId: string) {
  const queryClient = useQueryClient();
  const { readAgain } = useOwnershipWrites();

  const queryKey = ["customers", "contact", contactId];

  async function done(request: Promise<{ error?: Refusal; response: Response }>) {
    const { error, response } = await request;
    if (!response.ok) throw new ApiError(response, error);
  }

  return {
    readAgain: () => readAgain(contactId),
    // For the question of accepting, which says what happens to the record as it is now.
    readVersion: async () => (await readBefore<Contact>(queryClient, queryKey))?.version,
    // After reading again: the page may still have to draw that the record is gone.
    isGone: () => refusalOf(queryClient.getQueryState(queryKey)?.error) !== undefined,
    forget() {
      queryClient.removeQueries({ queryKey });
      void readAgain(contactId);
    },
    async ask(reason: string) {
      await answer(
        api.POST("/api/contacts/{id}/ownership-requests", {
          params: { path: { id: contactId } },
          body: { reason: reason || null },
        }),
      );
      await readAgain(contactId);
    },
    accept: (id: string, version: number) =>
      done(api.POST("/api/ownership-requests/{id}/accept", { params: { path: { id } }, body: { version } })),
    refuse: (id: string) => done(api.POST("/api/ownership-requests/{id}/refuse", { params: { path: { id } } })),
    cancel: (id: string) => done(api.POST("/api/ownership-requests/{id}/cancel", { params: { path: { id } } })),
  };
}
