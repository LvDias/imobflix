import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { thenReread } from "@/components/shared/read-again";
import { answer } from "@/lib/api/answer";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages, readWhole, wholePage } from "@/lib/api/pages";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";
import { usePropertyPermissions } from "../../shared/api/use-properties";
import { developmentsKey } from "./use-developments";

type Schemas = components["schemas"];

export type Unit = Schemas["UnitDto"];
export type UnitTerms = Schemas["UnitTerms"];
export type UnitHistoryEntry = Schemas["UnitHistoryDto"];

export const unitsPerPage = 20;
export const unitsKey = [...developmentsKey, "units"];

// A reservation has a deal, so it also asks for the permission of the customers.
export function useUnitPermissions() {
  const { canWrite } = usePropertyPermissions();
  const { data: user } = useCurrentUser();
  return { canWrite, canReserve: canWrite && Boolean(user?.workspace?.permissions.includes("customer:write")) };
}

async function readUnits(
  id: string,
  query: { page: number; per_page: number; removed?: boolean; floor_plan_id?: string },
  signal: AbortSignal,
) {
  const { data, error, response } = await api.GET("/api/developments/{id}/units", { params: { path: { id }, query }, signal });
  if (!data) throw new ApiError(response, error);
  return data;
}

const readUnit = (id: string, unit_id: string, signal?: AbortSignal) =>
  answer(api.GET("/api/developments/{id}/units/{unit_id}", { params: { path: { id, unit_id } }, signal }));

export function useUnits(developmentId: string, page: number, removed = false) {
  return useQuery({
    queryKey: [...unitsKey, developmentId, "list", removed, page],
    queryFn: ({ signal }) => readUnits(developmentId, { page, per_page: unitsPerPage, removed }, signal),
    placeholderData: keepPreviousData,
  });
}

// Every one of a floor plan, to choose from. shortcut: no search, and 100 units per request, one request after the other;
// search in the API and read one page at a time when a floor plan has more than a few hundred units.
export function usePlanUnits(developmentId: string, floor_plan_id: string) {
  return useQuery({
    queryKey: [...unitsKey, developmentId, "of-plan", floor_plan_id],
    queryFn: ({ signal }) =>
      readWhole((page) => readUnits(developmentId, { page, per_page: wholePage, floor_plan_id }, signal)),
  });
}

// `dealVersion`: what changes the deal may end its reservation, and nothing else would tell this reading.
export function useUnitOfDeal(developmentId: string, unitId: string, dealVersion: number) {
  return useQuery({
    queryKey: [...unitsKey, developmentId, "one", unitId, dealVersion],
    queryFn: ({ signal }) => readUnit(developmentId, unitId, signal),
    placeholderData: (before) => (before?.id === unitId ? before : undefined),
  });
}

export function useUnitHistory(id: string, unit_id: string) {
  return useInfiniteQuery({
    queryKey: [...unitsKey, id, "history", unit_id],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/developments/{id}/units/{unit_id}/history", {
        params: { path: { id, unit_id }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    // The API gives these rows no id. In one instant there is at most one row of each kind.
    select: (loaded) =>
      joinPages({
        pages: loaded.pages.map(({ data, meta }) => ({
          meta,
          data: data.map((row) => ({ ...row, id: `${row.changed_at},${row.kind}` })),
        })),
      }),
  });
}

export function useUnitWrites(id: string) {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: unitsKey });
  // Also after a refusal: it says that the unit changed, and the page shows how it is now.
  const write = (request: Promise<Unit>) => thenReread(request, refresh);
  const at = ({ id: unit_id }: Unit) => ({ path: { id, unit_id } });
  const from = (unit: Unit) => ({ ...at(unit), query: { version: unit.version } });

  return {
    refresh,
    // Undefined when it was removed.
    async reload(unitId: string) {
      const unit = await readUnit(id, unitId);
      return unit.is_removed ? undefined : unit;
    },
    add: (action_id: string, unit: UnitTerms) =>
      write(answer(api.POST("/api/developments/{id}/units", { params: { path: { id } }, body: { action_id, unit } }))),
    update: (unit: Unit, terms: UnitTerms) =>
      write(
        answer(
          api.PUT("/api/developments/{id}/units/{unit_id}", { params: at(unit), body: { version: unit.version, unit: terms } }),
        ),
      ),
    check: (unit: Unit) =>
      write(
        answer(api.PUT("/api/developments/{id}/units/{unit_id}/check", { params: at(unit), body: { version: unit.version } })),
      ),
    reserve: (unit: Unit, body: Omit<Schemas["ReserveUnitBody"], "version">) =>
      write(
        answer(
          api.POST("/api/developments/{id}/units/{unit_id}/reservation", {
            params: at(unit),
            body: { ...body, version: unit.version },
          }),
        ),
      ),
    renew: (unit: Unit, ends_at: string) =>
      write(
        answer(
          api.PUT("/api/developments/{id}/units/{unit_id}/reservation", {
            params: at(unit),
            body: { version: unit.version, ends_at },
          }),
        ),
      ),
    release: (unit: Unit) =>
      write(answer(api.DELETE("/api/developments/{id}/units/{unit_id}/reservation", { params: from(unit) }))),
    sell: (unit: Unit) =>
      write(answer(api.PUT("/api/developments/{id}/units/{unit_id}/sale", { params: at(unit), body: { version: unit.version } }))),
    undoSale: (unit: Unit) => write(answer(api.DELETE("/api/developments/{id}/units/{unit_id}/sale", { params: from(unit) }))),
    remove: (unit: Unit) => write(answer(api.DELETE("/api/developments/{id}/units/{unit_id}", { params: from(unit) }))),
    restore: (unit: Unit) =>
      write(
        answer(
          api.POST("/api/developments/{id}/units/{unit_id}/restoration", {
            params: at(unit),
            body: { version: unit.version },
          }),
        ),
      ),
  };
}
