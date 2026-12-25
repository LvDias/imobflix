import { useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { answer } from "./answer";
import { usePropertyAccess } from "./use-property-access";

// In an agency, to who does not see the owners, whether or not there is any.
export const askCaptorOfOwner =
  "Confira com quem capta o imóvel se o proprietário precisa entrar neste negócio.";

export const ownerIsOut = "O proprietário do imóvel não está neste negócio.";

type Owner = components["schemas"]["PropertyOwnerDto"];

// Who may enter a deal: not somebody taken out of Clientes, nor a customer that the reader does not see.
export const canEnterDeal = (owner: Owner): owner is Owner & { contact_id: string } =>
  !owner.is_removed && Boolean(owner.contact_id);

// When nobody of them may enter: the captor asks for the customers of somebody else, and the removed ones are nobody's.
export const whyNobodyEnters = (owners: Owner[]) =>
  owners.every(({ is_removed }) => is_removed)
    ? "O cadastro do proprietário foi removido de Clientes."
    : "Peça ao titular ou a um administrador para incluir.";

// In an agency who reads only what the team reads has no owners to ask for.
export type SeenProperty = {
  listing?: {
    sees_everything: boolean;
    is_captor?: boolean;
    captor?: { name: string } | null;
    // Null when the captor sees every deal of the agency.
    following_captor_id?: string | null;
  } | null;
};
export const seesOwners = ({ listing }: SeenProperty) => listing?.sees_everything ?? true;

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
