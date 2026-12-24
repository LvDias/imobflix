import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { isInAgency, useCurrentUser } from "@/lib/session";

// shortcut: the count is not in the generated types yet, remove it when they bring missing_files_count
export type Arrival = components["schemas"]["ArrivalDto"] & { missing_files_count?: number };
export type ArrivalStep = "told" | "reviewed";

const arrivalKey = (contactId: string) => ["customers", "arrival", contactId];

// Nobody arrives in an agency.
function useReceivesArrivals() {
  const { data: user } = useCurrentUser();
  return Boolean(user && !isInAgency(user) && user.workspace?.permissions.includes("customer:read"));
}

export function useArrival(contactId: string) {
  return useQuery({
    queryKey: arrivalKey(contactId),
    enabled: useReceivesArrivals(),
    queryFn: async ({ signal }): Promise<Arrival | null> => {
      const { data, error, response } = await api.GET("/api/contacts/{id}/arrival", {
        params: { path: { id: contactId } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data.data;
    },
  });
}

export function usePendingArrivals() {
  return useQuery({
    queryKey: ["customers", "pending-arrivals"],
    enabled: useReceivesArrivals(),
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/contacts", {
        params: { query: { arrival: "pending", per_page: 1 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data.meta.total;
    },
  });
}

export function useMarkArrival(contactId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: async (step: ArrivalStep) => {
      const params = { path: { id: contactId } };
      const { error, response } =
        step === "told"
          ? await api.POST("/api/contacts/{id}/arrival/told", { params })
          : await api.POST("/api/contacts/{id}/arrival/reviewed", { params });
      if (!response.ok) throw new ApiError(response, error);
    },
    onSuccess: async (_, step) => {
      const queryKey = arrivalKey(contactId);
      await queryClient.cancelQueries({ queryKey });
      // Marked even if the reading that follows fails. Somebody may have marked it before: the reading brings that day.
      queryClient.setQueryData<Arrival | null>(
        queryKey,
        (arrival) => arrival && { ...arrival, [`${step}_at`]: new Date().toISOString() },
      );
      void queryClient.invalidateQueries({ queryKey: ["customers"] });
    },
  });
}
