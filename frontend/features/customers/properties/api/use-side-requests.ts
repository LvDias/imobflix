import { useQuery, useQueryClient } from "@tanstack/react-query";
import { whileOnline } from "@/components/shared/read-again";
import { answer } from "@/features/customers/shared/api/answer";
import { useReadsInAgency } from "@/features/customers/shared/api/use-ownership";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { refusalOf } from "@/components/shared/use-refused-record";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export type SideRequest = components["schemas"]["PropertySideRequestDto"];
export type Side = SideRequest["belongs_to"];

const sideKey = ["properties", "side-requests"];

type Filters = { property_id?: string; status?: SideRequest["status"]; answerable?: boolean; per_page: number };

async function read(query: Filters, signal: AbortSignal) {
  const { data, error, response } = await api.GET("/api/properties/side-requests", { params: { query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

// There is one open at most.
export function useOpenSideRequest(propertyId: string, enabled: boolean) {
  return useQuery({
    queryKey: [...sideKey, propertyId],
    enabled,
    queryFn: async ({ signal }) =>
      (await read({ property_id: propertyId, status: "open", per_page: 1 }, signal)).data[0] ?? null,
  });
}

// The open requests that wait for the answer of the reader.
export function useSideRequestsToAnswer() {
  const { canRead } = usePropertyAccess();
  return useQuery({
    queryKey: [...sideKey, "to-answer"],
    enabled: useReadsInAgency() && canRead,
    queryFn: ({ signal }) => read({ answerable: true, per_page: 5 }, signal),
  });
}

export function useSideRequestWrites(id: string) {
  const queryClient = useQueryClient();
  const record = ["properties", "record", id];
  const path = (request_id: string) => ({ params: { path: { id, request_id } } });
  return {
    ask: (belongs_to: Side) =>
      answer(api.POST("/api/properties/{id}/side-requests", { params: { path: { id } }, body: { belongs_to } })),
    accept: (request: string) => answer(api.POST("/api/properties/{id}/side-requests/{request_id}/accept", path(request))),
    refuse: (request: string) => answer(api.POST("/api/properties/{id}/side-requests/{request_id}/refuse", path(request))),
    cancel: (request: string) => answer(api.POST("/api/properties/{id}/side-requests/{request_id}/cancel", path(request))),
    // After reading again: the page may still have to draw that the record is gone.
    isGone: () => refusalOf(queryClient.getQueryState(record)?.error) !== undefined,
    // `whole`: whose it is may have changed, and with it what each one sees and does in the property and in its deals.
    async readAgain(whole: boolean) {
      if (whole) {
        void queryClient.invalidateQueries({ queryKey: ["customers"] });
        void queryClient.invalidateQueries({ queryKey: ["properties"] });
        await whileOnline(queryClient.refetchQueries({ queryKey: record, exact: true }));
      }
      await whileOnline(queryClient.invalidateQueries({ queryKey: sideKey }));
    },
  };
}
