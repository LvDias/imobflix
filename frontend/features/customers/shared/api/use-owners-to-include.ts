import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import { answer } from "./answer";
import { usePropertyAccess } from "./use-property-access";

// Read every time it is needed, because the owners change on the page of the property.
export function useOwnersToInclude(propertyId: string | undefined) {
  const { canRead } = usePropertyAccess();
  return useQuery({
    queryKey: ["customers", "owners-to-include", propertyId],
    queryFn: async ({ signal }) => {
      const params = { path: { id: String(propertyId) } };
      const { owners } = await answer(api.GET("/api/properties/{id}/owners", { params, signal }));
      return owners.filter(({ is_removed }) => !is_removed);
    },
    enabled: canRead && propertyId !== undefined,
    refetchOnMount: "always",
  });
}
