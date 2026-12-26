import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages } from "@/lib/api/pages";
import type { components, operations } from "@/lib/api/schema";
import { coversWait, keepCovers, type WithAddresses } from "../../shared/api/photo-addresses";
import { propertiesKey } from "../../shared/api/use-properties";

type Schemas = components["schemas"];

export type Development = Schemas["DevelopmentDto"];
export type DevelopmentSummary = Schemas["DevelopmentSummaryDto"];
export type DevelopmentFilters = Omit<
  NonNullable<operations["listDevelopments"]["parameters"]["query"]>,
  "page" | "per_page"
>;
export type NewDevelopment = Schemas["RegisterDevelopmentBody"];
export type DevelopmentChange = Omit<Schemas["UpdateDevelopmentBody"], "version">;
export type RemovedDevelopment = Schemas["RemovedDevelopmentDto"];
export type SameDevelopment = Schemas["SameNameDevelopmentDto"];
export type Developer = Schemas["DeveloperDto"];
export type FloorPlan = Schemas["FloorPlanDto"];
export type FloorPlanTerms = Schemas["FloorPlanTerms"];
export type PriceList = Schemas["PriceListDto"];
export type PriceListDetail = Schemas["PriceListDetailDto"];
export type PriceListChange = Schemas["PriceListChangeDto"];
export type DevelopmentHistoryEntry = Schemas["DevelopmentHistoryDto"];

export const developmentsPerPage = 20;
// Under the key of the properties: who may not see them any more loses these too.
export const developmentsKey = [...propertiesKey, "developments"];
export const developmentKey = (id: string) => [...developmentsKey, "record", id];

export function useDevelopments(filters: DevelopmentFilters, page: number, enabled = true) {
  const queryClient = useQueryClient();
  const queryKey = [...developmentsKey, "list", filters, page];
  return useQuery({
    queryKey,
    queryFn: async ({ signal }) => {
      const query = { ...filters, page, per_page: developmentsPerPage };
      const { data, error, response } = await api.GET("/api/developments", { params: { query }, signal });
      if (!data) throw new ApiError(response, error);
      return keepCovers(data, queryClient.getQueryData<WithAddresses<Schemas["DevelopmentListResponse"]>>(queryKey));
    },
    refetchInterval: ({ state }) => coversWait(state.data),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useDevelopmentPlaces() {
  return useQuery({
    queryKey: [...developmentsKey, "places"],
    queryFn: ({ signal }) => answer(api.GET("/api/developments/places", { signal })),
  });
}

// shortcut: suggests the first 100 developers, ask by the typed text if an account ever has more.
export function useDevelopers() {
  return useQuery({
    queryKey: [...developmentsKey, "developers"],
    queryFn: ({ signal }) => answer(api.GET("/api/developers", { params: { query: { per_page: 100 } }, signal })),
  });
}

export function useDevelopment(id: string) {
  return useQuery({
    ...keptForReturn,
    queryKey: developmentKey(id),
    queryFn: ({ signal }) => answer(api.GET("/api/developments/{id}", { params: { path: { id } }, signal })),
  });
}

export function useDevelopmentHistory(id: string) {
  return useInfiniteQuery({
    queryKey: [...developmentKey(id), "history"],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/developments/{id}/history", {
        params: { path: { id }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    // The API gives these rows no id. In one instant there is at most one row of each kind for each floor plan or list.
    select: (loaded) =>
      joinPages({
        pages: loaded.pages.map(({ data, meta }) => ({
          meta,
          data: data.map((row) => ({
            ...row,
            id: [row.changed_at, row.kind, row.floor_plan_name, row.price_list_starts_on].join(),
          })),
        })),
      }),
  });
}

export function useRemovedDevelopments(page: number, perPage = developmentsPerPage) {
  return useQuery({
    queryKey: [...developmentsKey, "removed", page, perPage],
    queryFn: async ({ signal }) => {
      const query = { page, per_page: perPage };
      const { data, error, response } = await api.GET("/api/developments/removed", { params: { query }, signal });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    placeholderData: keepPreviousData,
  });
}

/** The one of the account with the same name in the same city, when that is why the API refused. */
export function sameNameOf(error: unknown): SameDevelopment | undefined {
  if (!(error instanceof ApiError) || error.detail?.code !== "same_name") return;
  return (error.detail as Schemas["DevelopmentErrorDetail"]).development ?? undefined;
}

export function useDevelopmentWrites() {
  const queryClient = useQueryClient();

  async function keep(development: Development) {
    const queryKey = developmentKey(development.id);
    await queryClient.cancelQueries({ queryKey, exact: true });
    queryClient.setQueryData(queryKey, development);
    void queryClient.invalidateQueries({ queryKey: developmentsKey });
    return development;
  }

  async function reload(id: string) {
    const queryKey = developmentKey(id);
    await queryClient.refetchQueries({ queryKey, exact: true }, { throwOnError: true });
    return queryClient.getQueryData<Development>(queryKey);
  }

  // The ranges, the lowest price and what is missing come with the record. What was saved stays saved if it does not come.
  async function refresh(id: string) {
    void queryClient.invalidateQueries({
      queryKey: developmentsKey,
      predicate: ({ queryKey }) => queryKey.join() !== developmentKey(id).join(),
    });
    await reload(id).catch(() => {});
  }

  return {
    refresh,
    async register(body: NewDevelopment) {
      try {
        return await keep(await answer(api.POST("/api/developments", { body })));
      } catch (error) {
        // Whoever goes to check must see what was saved.
        if (error instanceof Error && isUnconfirmed(error)) void queryClient.invalidateQueries({ queryKey: developmentsKey });
        throw error;
      }
    },
    update: async ({ id, version }: Pick<Development, "id" | "version">, change: DevelopmentChange) =>
      keep(await answer(api.PATCH("/api/developments/{id}", { params: { path: { id } }, body: { ...change, version } }))),
    async renameDeveloper({ id, version }: Developer, name: string) {
      try {
        return await answer(api.PUT("/api/developers/{id}", { params: { path: { id } }, body: { name, version } }));
      } finally {
        void queryClient.invalidateQueries({ queryKey: developmentsKey });
      }
    },
    async remove({ id, version }: Development) {
      // The lists are read again after a failure too: the record may be gone, or removed without an answer.
      try {
        const { error, response } = await api.DELETE("/api/developments/{id}", {
          params: { path: { id }, query: { version } },
        });
        if (!response.ok) throw new ApiError(response, error);
      } finally {
        void queryClient.invalidateQueries({ queryKey: developmentKey(id), refetchType: "none" });
        void queryClient.invalidateQueries({
          queryKey: developmentsKey,
          predicate: ({ queryKey }) => !queryKey.includes(id),
        });
      }
    },
    async restore(id: string) {
      try {
        return await answer(api.POST("/api/developments/{id}/restoration", { params: { path: { id } } }));
      } finally {
        await queryClient.invalidateQueries({ queryKey: developmentsKey });
      }
    },
    reload,
  };
}

export function useFloorPlanWrites(developmentId: string) {
  const { refresh } = useDevelopmentWrites();
  const pathOf = ({ id }: FloorPlan) => ({ id: developmentId, floor_plan_id: id });

  async function thenRefresh(call: Promise<FloorPlan>) {
    const plan = await call;
    await refresh(developmentId);
    return plan;
  }

  return {
    add: (action_id: string, floor_plan: FloorPlanTerms) =>
      thenRefresh(
        answer(
          api.POST("/api/developments/{id}/floor-plans", {
            params: { path: { id: developmentId } },
            body: { action_id, floor_plan },
          }),
        ),
      ),
    update: (plan: FloorPlan, floor_plan: FloorPlanTerms) =>
      thenRefresh(
        answer(
          api.PUT("/api/developments/{id}/floor-plans/{floor_plan_id}", {
            params: { path: pathOf(plan) },
            body: { version: plan.version, floor_plan },
          }),
        ),
      ),
    check: (plan: FloorPlan) =>
      thenRefresh(
        answer(
          api.PUT("/api/developments/{id}/floor-plans/{floor_plan_id}/availability", {
            params: { path: pathOf(plan) },
            body: { version: plan.version, availability: plan.availability },
          }),
        ),
      ),
    async remove(plan: FloorPlan) {
      const { error, response } = await api.DELETE("/api/developments/{id}/floor-plans/{floor_plan_id}", {
        params: { path: pathOf(plan), query: { version: plan.version } },
      });
      if (!response.ok) throw new ApiError(response, error);
      await refresh(developmentId);
    },
  };
}
