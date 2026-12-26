import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { removedOrGone } from "@/components/shared/lost-write";
import { rereadOverviewIfRefused } from "@/components/shared/property-overview";
import { answer } from "@/features/customers/shared/api/answer";
import { readAgain } from "@/components/shared/read-again";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { rentalsKey } from "./use-rentals";

type Schemas = components["schemas"];

export type Property = Pick<Schemas["PropertyDto"], "id" | "version" | "listing">;
export type PropertyOwners = Schemas["PropertyOwnersDto"];
export type PropertyOwner = Schemas["PropertyOwnerDto"];
export type RegistryNumber = Schemas["MaskedRegistryNumberDto"];
export type PropertyMatch = Schemas["PropertyMatchDto"];

export const maxOwners = 10;

// The version is in the key because each section saves with the one it read: a change in another section reads this one again.
const ownersKey = (id: string) => ["customers", "property-owners", id];
const registryNumberKey = (id: string) => ["customers", "property-registry-number", id];

export function usePropertyOwners({ id, version }: Property) {
  return useQuery({
    queryKey: [...ownersKey(id), version],
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}/owners", { params: { path: { id } }, signal })),
    placeholderData: keepPreviousData,
    ...keptForReturn,
  });
}

export function useRegistryNumber({ id, version }: Property) {
  return useQuery({
    queryKey: [...registryNumberKey(id), version],
    queryFn: ({ signal }) =>
      answer(api.GET("/api/properties/{id}/registry-number", { params: { path: { id } }, signal })),
    placeholderData: keepPreviousData,
  });
}

export const registerOwner = (body: Pick<Schemas["RegisterContactBody"], "name" | "whatsapp" | "source" | "ownership">) =>
  answer(api.POST("/api/contacts", { body }));

export const findRegistryNumber = (id: string, registry_number: string) =>
  answer(api.POST("/api/properties/matches/registry-number", { body: { registry_number, except_id: id } }));

export async function revealRegistryNumber(id: string) {
  const { value } = await answer(
    api.POST("/api/properties/{id}/registry-number/reveals", { params: { path: { id } } }),
  );
  return value;
}

export function useCaptorChange(id: string) {
  const queryClient = useQueryClient();
  const recordKey = ["properties", "record", id];
  return {
    async change(version: number, member_id: string) {
      const saved = await rereadOverviewIfRefused(
        queryClient,
        id,
        answer(api.PUT("/api/properties/{id}/captor", { params: { path: { id } }, body: { version, member_id } })),
      );
      void queryClient.invalidateQueries({ queryKey: ["properties"] });
      return saved;
    },
    readAgain: () => readAgain<Property>(queryClient, recordKey),
  };
}

export function usePropertyWrites({ id, version }: Property) {
  const queryClient = useQueryClient();

  // Shown at once under the version of the page, which only then reads the property again.
  async function keep(key: string[], saved: PropertyOwners | RegistryNumber) {
    await queryClient.cancelQueries({ queryKey: key });
    queryClient.setQueryData([...key, version], saved);
    queryClient.setQueryData([...key, saved.property_version], saved);
    void queryClient.invalidateQueries({ queryKey: ["properties"] });
    void queryClient.invalidateQueries({ queryKey: ["customers"], predicate: ({ queryKey }) => !queryKey.includes(id) });
  }

  return {
    // `removed`: who leaves with this list. When the answer is lost, the list that is read says whether it worked.
    async setOwners(from: number, contact_ids: string[], removed?: string) {
      let saved!: PropertyOwners;
      const request = answer(
        api.PUT("/api/properties/{id}/owners", { params: { path: { id } }, body: { version: from, contact_ids } }),
      ).then((data) => {
        saved = data;
      });
      const readOwners = async (signal: AbortSignal) => {
        saved = await answer(api.GET("/api/properties/{id}/owners", { params: { path: { id } }, signal }));
        // Who is not seen any more comes with a reference that was not in the list: it may be the one who leaves.
        return saved.owners.map(({ contact_id, reference }) => ({
          id: contact_id ?? contact_ids.find((id) => id === reference) ?? removed ?? "",
        }));
      };
      await rereadOverviewIfRefused(queryClient, id, removed ? removedOrGone(request, removed, readOwners) : request);
      await keep(ownersKey(id), saved);
      // `can_register` of the rentals depends on there being an owner.
      void queryClient.invalidateQueries({ queryKey: [...rentalsKey, id] });
    },
    async setRegistryNumber(from: number, registry_number: string) {
      const saved = await rereadOverviewIfRefused(
        queryClient,
        id,
        answer(
          api.PUT("/api/properties/{id}/registry-number", {
            params: { path: { id } },
            body: { version: from, registry_number: registry_number || null },
          }),
        ),
      );
      await keep(registryNumberKey(id), saved);
    },
  };
}
