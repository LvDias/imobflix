import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answer } from "./answer";
import { usePropertyAccess } from "./use-property-access";

// In an agency, to who does not see the owners, whether or not there is any.
export const askCaptorOfOwner =
  "Confira com quem capta o imóvel se o proprietário precisa entrar neste negócio.";

// To the captor of a property whose owners are all customers of somebody else.
export const ownerIsOut = "O proprietário do imóvel não está neste negócio.";
export const askToIncludeOwner = "Peça ao titular ou a um administrador para incluir.";

type Owner = components["schemas"]["PropertyOwnerDto"];

// Who may enter a deal: not somebody taken out of Clientes, nor a customer that the reader does not see.
export const canEnterDeal = (owner: Owner): owner is Owner & { contact_id: string } =>
  !owner.is_removed && Boolean(owner.contact_id);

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
