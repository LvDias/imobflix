import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { keptForReturn } from "@/lib/kept-for-return";
import { useCurrentUser } from "@/lib/session";

type Schemas = components["schemas"];

export type Property = Schemas["PropertyDto"];
export type PropertySummary = Schemas["PropertySummaryDto"];
export type PropertyFilters = Omit<NonNullable<operations["listProperties"]["parameters"]["query"]>, "page" | "per_page">;
export type NewProperty = Schemas["RegisterPropertyBody"];
export type PropertyChange = Omit<Schemas["UpdatePropertyBody"], "version">;
export type Address = Omit<Schemas["PropertyMatchesBody"], "except_id">;
export type PropertyMatch = Schemas["PropertyMatchDto"];

export const propertiesPerPage = 20;
export const propertiesKey = ["properties"];
export const propertyKey = (id: string) => [...propertiesKey, "record", id];

export function usePropertyPermissions() {
  const permissions = useCurrentUser().data?.workspace?.permissions ?? [];
  return { canWrite: permissions.includes("property:write"), canManage: permissions.includes("property:manage") };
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
    ...keptForReturn,
    queryFn: ({ signal }) => answer(api.GET("/api/properties/places", { signal })),
  });
}

export function useProperty(id: string) {
  return useQuery({
    queryKey: propertyKey(id),
    ...keptForReturn,
    queryFn: ({ signal }) => answer(api.GET("/api/properties/{id}", { params: { path: { id } }, signal })),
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

  return {
    register: async (body: NewProperty) => keep(await answer(api.POST("/api/properties", { body }))),
    update: async ({ id, version }: Property, change: PropertyChange) =>
      keep(
        await answer(api.PATCH("/api/properties/{id}", { params: { path: { id } }, body: { ...change, version } })),
      ),
    setStatus: async ({ id, version }: Property, status: Property["status"]) =>
      keep(await answer(api.PUT("/api/properties/{id}/status", { params: { path: { id } }, body: { status, version } }))),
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
