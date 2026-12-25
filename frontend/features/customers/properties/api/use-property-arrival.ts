import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { isInAgency, useCurrentUser } from "@/lib/session";

export type PropertyArrival = components["schemas"]["PropertyArrivalDto"];

const arrivalKey = (id: string) => ["customers", "property-arrival", id];

// None arrives in an agency.
export function usePropertyArrival(id: string) {
  const { data: user } = useCurrentUser();
  return useQuery({
    queryKey: arrivalKey(id),
    enabled: Boolean(user && !isInAgency(user)),
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}/arrival", { params: { path: { id } }, signal })),
  });
}

export function useReviewArrival(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    networkMode: "always",
    mutationFn: async () => {
      const { error, response } = await api.POST("/api/properties/{id}/arrival/reviewed", { params: { path: { id } } });
      if (!response.ok) throw new ApiError(response, error);
    },
    onSuccess: async () => {
      const queryKey = arrivalKey(id);
      await queryClient.cancelQueries({ queryKey });
      // Marked even if the reading that follows fails.
      queryClient.setQueryData<PropertyArrival | null>(
        queryKey,
        (arrival) => arrival && { ...arrival, reviewed_at: new Date().toISOString() },
      );
      void queryClient.invalidateQueries({ queryKey });
      // The badge of the list and the block of Início.
      void queryClient.invalidateQueries({ queryKey: ["properties"] });
    },
  });
}
