import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import { answer } from "./answer";
import { useIsInAgency, useOwnershipWrites } from "./use-ownership";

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
  const { data: user } = useCurrentUser();
  const inAgency = useIsInAgency();
  return useQuery({
    queryKey: ["customers", "ownership-requests", "to-answer"],
    enabled: inAgency && Boolean(user?.workspace?.permissions.includes("customer:read")),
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
    // The version it is in after the reading.
    async readAgain() {
      await readAgain(contactId);
      return queryClient.getQueryData<Contact>(queryKey)?.version;
    },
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
