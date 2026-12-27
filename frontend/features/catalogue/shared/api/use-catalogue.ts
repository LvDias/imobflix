import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { rereadAfter } from "@/components/shared/read-again";
import { answer } from "@/lib/api/answer";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";

type Schemas = components["schemas"];
export type Participation = Schemas["CatalogueParticipationDto"];

// Everything read of the catalogue starts with this key, and leaves the memory with the access.
export const catalogueKey = ["catalogue"];
export const participationKey = [...catalogueKey, "participation"];
export const offerKey = (id: string) => [...catalogueKey, "offer", id];
export const requestsKey = [...catalogueKey, "requests"];
export const noticesKey = [...catalogueKey, "notices"];

export function useCatalogueAccess() {
  const { data: user } = useCurrentUser();
  const permissions = user?.workspace?.permissions;
  return {
    canSee: Boolean(user?.catalogue_enabled && permissions?.includes("property:read")),
    canWrite: Boolean(permissions?.includes("workspace:write")),
  };
}

export function useParticipation() {
  const { canSee } = useCatalogueAccess();
  return useQuery({
    queryKey: participationKey,
    queryFn: ({ signal }) => answer(api.GET("/api/catalogue/participation", { signal })),
    enabled: canSee,
  });
}

// The numbers, and never the list of the requests: reading that one is what marks them as seen.
export const useCatalogueNotices = (enabled: boolean) =>
  useQuery({
    queryKey: noticesKey,
    queryFn: ({ signal }) => answer(api.GET("/api/catalogue/notices", { signal })),
    enabled,
  });

export function useEnterCatalogue() {
  const queryClient = useQueryClient();
  const reload = () => queryClient.invalidateQueries({ queryKey: participationKey });
  const enter = useMutation({
    mutationFn: (body: Schemas["SaveCatalogueParticipationBody"]) => answer(api.PUT("/api/catalogue/participation", { body })),
    onSuccess: (participation) => queryClient.setQueryData(participationKey, participation),
    // Without an answer it may have been saved: then the page opens by itself.
    onError: (error) => rereadAfter(reload, error),
  });
  return { enter, reload };
}
