import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { isInAgency, useCurrentUser } from "@/lib/session";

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

export const overviewKey = (id: string) => [...propertyKey(id), "overview"];

export function usePropertyPermissions() {
  const { data: user } = useCurrentUser();
  return {
    // Not property:write, which who works in an agency has before the API takes anything there.
    canWrite: Boolean(user?.can_register_properties),
    canManage: Boolean(user?.workspace?.permissions.includes("property:manage")),
  };
}

export function useInAgency() {
  const { data: user } = useCurrentUser();
  return Boolean(user && isInAgency(user));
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
  return useQuery({
    queryKey: [...propertiesKey, "list", filters, page, perPage],
    queryFn: async ({ signal }) => {
      const query = { ...filters, page, per_page: perPage };
      const { data, error, response } = await api.GET("/api/properties", { params: { query }, signal });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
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

  async function keep(property: Property) {
    const queryKey = propertyKey(property.id);
    await queryClient.cancelQueries({ queryKey, exact: true });
    queryClient.setQueryData(queryKey, property);
    void queryClient.invalidateQueries({ queryKey: propertiesKey });
    return property;
  }

  // Refused: somebody else may be the captor now, and the overview says so. An individual account has none to read.
  async function change<Data>(id: string, request: Promise<Data>) {
    try {
      return await request;
    } catch (error) {
      if (error instanceof ApiError && (error.status === 403 || error.status === 404)) {
        void queryClient.invalidateQueries({ queryKey: overviewKey(id), exact: true });
      }
      throw error;
    }
  }

  return {
    register: async (body: NewProperty) => keep(await answer(api.POST("/api/properties", { body }))),
    update: async ({ id, version }: Property, values: PropertyChange) =>
      keep(
        await change(
          id,
          answer(api.PATCH("/api/properties/{id}", { params: { path: { id } }, body: { ...values, version } })),
        ),
      ),
    setStatus: async ({ id, version }: Property, status: Property["status"]) =>
      keep(
        await change(
          id,
          answer(api.PUT("/api/properties/{id}/status", { params: { path: { id } }, body: { status, version } })),
        ),
      ),
    async remove({ id, version }: Property) {
      const { error, response } = await api.DELETE("/api/properties/{id}", { params: { path: { id }, query: { version } } });
      if (!response.ok) throw new ApiError(response, error);
      void queryClient.invalidateQueries({ queryKey: propertyKey(id), refetchType: "none" });
      void queryClient.invalidateQueries({
        queryKey: propertiesKey,
        predicate: ({ queryKey }) => !queryKey.includes(id),
      });
    },
    async reload(id: string) {
      const queryKey = propertyKey(id);
      await queryClient.refetchQueries({ queryKey, exact: true }, { throwOnError: true });
      return queryClient.getQueryData<Property>(queryKey);
    },
  };
}
