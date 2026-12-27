import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { useAsAsked } from "@/components/shared/as-asked";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { propertyOverviewKey, rereadOverviewIfRefused } from "@/components/shared/property-overview";
import { answer } from "@/lib/api/answer";
import { readAgain } from "@/components/shared/read-again";
import { api, ApiError } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { isInAgency, useCurrentUser } from "@/lib/session";
import { coversWait, keepCovers, type WithAddresses } from "./photo-addresses";

type Schemas = components["schemas"];

export type Property = Schemas["PropertyDto"];
// What the whole team of an agency reads: without the owner, the exact address and the notes.
export type PropertyOverview = Schemas["PropertyOverviewDto"];
export type PropertyListing = Schemas["PropertyListingDto"];
export type PropertySummary = Schemas["PropertySummaryDto"];
export type PropertyFilters = Omit<NonNullable<operations["listProperties"]["parameters"]["query"]>, "page" | "per_page">;
export type NewProperty = Schemas["RegisterPropertyBody"];
export type PropertyChange = Omit<Schemas["UpdatePropertyBody"], "version">;
export type Address = Omit<Schemas["PropertyMatchesBody"], "except_id">;
export type PropertyMatch = Schemas["PropertyMatchDto"];

export const propertiesPerPage = 20;
export const propertiesKey = ["properties"];
export const propertyKey = (id: string) => [...propertiesKey, "record", id];

export const overviewKey = propertyOverviewKey;

export function usePropertyPermissions() {
  const { data: user } = useCurrentUser();
  return {
    // Not property:write, which who works in an agency has before the API takes anything there.
    canWrite: Boolean(user?.can_register_properties),
    canManage: Boolean(user?.workspace?.permissions.includes("property:manage")),
  };
}

// An agency says it of each property. In an individual account it is the same for all.
export function useCanEditProperty({ listing }: Pick<Property, "listing">) {
  const { canWrite } = usePropertyPermissions();
  return listing ? listing.can_edit : canWrite;
}

export function useInAgency() {
  const { data: user } = useCurrentUser();
  return Boolean(user && isInAgency(user));
}

// Then the text may be the name of a customer, and goes in no address.
export function useSearchesOwners() {
  const { data: user } = useCurrentUser();
  return Boolean(user?.owner_search_enabled && user.workspace?.permissions.includes("customer:read"));
}

export function useProperties({
  filters,
  page,
  perPage = propertiesPerPage,
  enabled = true,
}: {
  filters: PropertyFilters;
  page: number;
  perPage?: number;
  enabled?: boolean;
}) {
  const queryClient = useQueryClient();
  const byOwner = useSearchesOwners() && Boolean(filters.text);
  const queryKey = [...propertiesKey, "list", filters, page, perPage, byOwner];
  return useQuery({
    queryKey,
    queryFn: async ({ signal }) => {
      const query = { ...filters, page, per_page: perPage };
      const { data, error, response } = byOwner
        ? await api.POST("/api/properties/searches", { body: query, signal })
        : await api.GET("/api/properties", { params: { query }, signal });
      if (!data) throw new ApiError(response, error);
      return keepCovers(data, queryClient.getQueryData<WithAddresses<Schemas["PropertyListResponse"]>>(queryKey));
    },
    refetchInterval: ({ state }) => coversWait(state.data),
    placeholderData: keepPreviousData,
    gcTime: byOwner ? 0 : undefined,
    enabled,
  });
}

// Who has some that the person sees.
export function useCaptors(enabled: boolean) {
  return useQuery({
    queryKey: [...propertiesKey, "captors"],
    queryFn: ({ signal }) => answer(api.GET("/api/properties/captors", { signal })),
    enabled,
  });
}

export function usePlaces() {
  return useQuery({
    queryKey: [...propertiesKey, "places"],
    queryFn: ({ signal }) => answer(api.GET("/api/properties/places", { signal })),
  });
}

// In an individual account everybody reads everything, and the API has no overview.
export function usePropertyOverview(id: string, enabled: boolean) {
  return useQuery({
    queryKey: overviewKey(id),
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}/overview", { params: { path: { id } }, signal })),
    ...keptForReturn,
    enabled,
  });
}

export function useProperty(id: string, enabled = true) {
  return useQuery({
    queryKey: propertyKey(id),
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}", { params: { path: { id } }, signal })),
    ...keptForReturn,
    enabled,
  });
}

export const findMatches = (address: Address, exceptId: string) =>
  answer(api.POST("/api/properties/matches", { body: { ...address, except_id: exceptId } }));

export function usePropertyWrites() {
  const queryClient = useQueryClient();
  const orAsAsked = useAsAsked();

  async function keep(property: Property) {
    const queryKey = propertyKey(property.id);
    await queryClient.cancelQueries({ queryKey, exact: true });
    // Who saves is not told of the ones that may be the same: what the last reading said stays until the next one.
    queryClient.setQueryData<Property>(queryKey, (before) => ({
      ...property,
      may_be_repeated_of: before?.may_be_repeated_of,
    }));
    void queryClient.invalidateQueries({ queryKey: propertiesKey });
    return property;
  }

  const change = <Data>(id: string, request: Promise<Data>) => rereadOverviewIfRefused(queryClient, id, request);

  return {
    async register(body: NewProperty) {
      try {
        return await keep(await answer(api.POST("/api/properties", { body })));
      } catch (error) {
        // Whoever goes to check must see what was saved.
        if (error instanceof Error && isUnconfirmed(error)) void queryClient.invalidateQueries({ queryKey: propertiesKey });
        throw error;
      }
    },
    update: async ({ id, version }: Property, values: PropertyChange) =>
      keep(
        await change(
          id,
          answer(api.PATCH("/api/properties/{id}", { params: { path: { id } }, body: { ...values, version } })),
        ),
      ),
    updatePrices: async ({ id, version }: Property, values: PropertyChange) => {
      const params = { path: { id } };
      const request = answer(api.PATCH("/api/properties/{id}", { params, body: { ...values, version } }));
      return keep(await change(id, orAsAsked(request, values, (signal) => answer(api.GET("/api/properties/{id}", { params, signal })))));
    },
    setStatus: async ({ id, version }: Property, status: Property["status"]) =>
      keep(
        await change(
          id,
          orAsAsked(
            answer(api.PUT("/api/properties/{id}/status", { params: { path: { id } }, body: { status, version } })),
            { status },
            (signal) => answer(api.GET("/api/properties/{id}", { params: { path: { id } }, signal })),
          ),
        ),
      ),
    async remove({ id, version }: Property) {
      const request = api
        .DELETE("/api/properties/{id}", { params: { path: { id }, query: { version } } })
        .then(({ error, response }) => {
          if (!response.ok) throw new ApiError(response, error);
        });
      // The lists are read again after a failure too: the record may be gone, or removed without an answer.
      try {
        await change(id, request);
      } finally {
        void queryClient.invalidateQueries({ queryKey: propertyKey(id), refetchType: "none" });
        void queryClient.invalidateQueries({
          queryKey: propertiesKey,
          predicate: ({ queryKey }) => !queryKey.includes(id),
        });
      }
    },
    async reload(id: string) {
      const queryKey = propertyKey(id);
      return readAgain<Property>(queryClient, queryKey);
    },
  };
}
