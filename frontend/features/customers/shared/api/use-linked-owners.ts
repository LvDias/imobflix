import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import { answer } from "./answer";
import { usePropertyAccess } from "./use-property-access";

// Also the ones removed from Clientes, who cannot enter a deal but do own the property.
// Read every time it is needed, because the owners change on the page of the property.
export function useLinkedOwners(propertyId: string | undefined) {
  const { canRead } = usePropertyAccess();
  return useQuery({
    queryKey: ["customers", "linked-owners", propertyId],
    queryFn: async ({ signal }) => {
      const params = { path: { id: String(propertyId) } };
      return (await answer(api.GET("/api/properties/{id}/owners", { params, signal }))).owners;
    },
    enabled: canRead && propertyId !== undefined,
    refetchOnMount: "always",
  });
}
