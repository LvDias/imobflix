import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { thenReread } from "@/components/shared/read-again";
import { businessDate } from "@/components/shared/business-date";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { useActionId } from "@/components/shared/use-action-id";
import { answer } from "@/features/customers/shared/api/answer";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages } from "@/lib/api/pages";
import { useCurrentUser } from "@/lib/session";
import type { ControlChoices, MonthAmounts, MonthDetail, MonthRecord } from "../schemas/month";
import type { NewRecord } from "../schemas/month-forms";
import { fromAmounts, fromChoices, fromRecord, toChange, toDetail, toMove, toSummary, type MonthControl } from "./month-answers";
import { rentalsKey, type RentalCorrection } from "./use-rentals";

// Under the key of the rentals of the property: what changes a rental changes its months too.
const monthsKey = (id: string, rental_id: string) => [...rentalsKey, id, "months", rental_id];

export function useHasRentalMonths() {
  const { canRead } = usePropertyAccess();
  return useCurrentUser().data?.rental_months_enabled === true && canRead;
}

// Without a rental, it reads nothing.
export function useMonthControl(id: string, rental_id = "") {
  return useQuery({
    queryKey: [...monthsKey(id, rental_id), "control"],
    queryFn: ({ signal }) =>
      answer(
        api.GET("/api/properties/{id}/rentals/{rental_id}/month-control", { params: { path: { id, rental_id } }, signal }),
      ),
    enabled: rental_id !== "",
    ...keptForReturn,
  });
}

export type AskedMoves =
  | { correction: RentalCorrection }
  | { control: Pick<MonthControl, "rental_version">; choices: ControlChoices };

// Not one request for each digit.
async function settled(signal: AbortSignal) {
  await new Promise((resolve) => setTimeout(resolve, 400));
  signal.throwIfAborted();
}

// The months that saving would change. It saves nothing.
export function useMonthMoves(id: string, rental_id: string, asked: AskedMoves | undefined) {
  const params = { path: { id, rental_id } };
  return useQuery({
    queryKey: ["customers", "property-rental-moves", id, rental_id, asked],
    queryFn: async ({ signal }) => {
      await settled(signal);
      const moves = await answer(
        asked && "control" in asked
          ? api.POST("/api/properties/{id}/rentals/{rental_id}/month-control-previews", {
              params,
              body: controlBody(asked.control, asked.choices),
              signal,
            })
          : api.POST("/api/properties/{id}/rentals/{rental_id}/correction-previews", {
              params,
              body: asked!.correction,
              signal,
            }),
      );
      return moves.months.map(toMove);
    },
    enabled: Boolean(asked),
    gcTime: 0,
  });
}

const controlBody = ({ rental_version }: Pick<MonthControl, "rental_version">, choices: ControlChoices) => ({
  rental_version,
  ...fromChoices(choices),
});

// The list starts at the next month, at most, and goes back: these rows reach the month in one reading.
export function monthsUpTo(month = "") {
  const [year, number] = month.split("-").map(Number);
  const [thisYear, thisMonth] = businessDate().split("-").map(Number);
  const rows = (thisYear - year) * 12 + thisMonth - number + 2;
  // The most that the API gives at once: an older one is looked for in the next pages.
  return rows > 12 ? Math.min(rows, 100) : 12;
}

export function useRentalMonths(id: string, rental_id: string, per_page: number) {
  return useInfiniteQuery({
    queryKey: [...monthsKey(id, rental_id), "list", per_page],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/{id}/rentals/{rental_id}/months", {
        params: { path: { id, rental_id }, query: { page: pageParam, per_page } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: (loaded) =>
      joinPages({
        pages: loaded.pages.map(({ data, meta }) => ({
          meta,
          data: data.map((month) => ({ ...toSummary(rental_id, month), id: month.month })),
        })),
      }),
    ...keptForReturn,
  });
}

// Without a month, or with `isRead` off, it reads only when asked with `refetch`.
export function useRentalMonth(id: string, rental_id: string, month = "", isRead = true) {
  return useQuery({
    queryKey: [...monthsKey(id, rental_id), "month", month],
    queryFn: async ({ signal }) =>
      toDetail(
        rental_id,
        await answer(
          api.GET("/api/properties/{id}/rentals/{rental_id}/months/{month}", {
            params: { path: { id, rental_id, month } },
            signal,
          }),
        ),
      ),
    enabled: isRead && month !== "",
    ...keptForReturn,
  });
}

export function useMonthChanges(id: string, rental_id: string, month: string) {
  return useInfiniteQuery({
    queryKey: [...monthsKey(id, rental_id), "changes", month],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/{id}/rentals/{rental_id}/months/{month}/changes", {
        params: { path: { id, rental_id, month }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: (loaded) =>
      joinPages({ pages: loaded.pages.map(({ data, meta }) => ({ meta, data: data.map(toChange) })) }),
  });
}

const versions = ({ rentalVersion, version }: MonthDetail) => ({ rental_version: rentalVersion, month_version: version });

export function useMonthWrites(id: string, rental_id: string) {
  const queryClient = useQueryClient();
  const actionIdOf = useActionId();
  const at = ({ month }: MonthDetail) => ({ id, rental_id, month });

  // Also after a refusal: it often means that something changed meanwhile.
  async function done(request: Promise<unknown>) {
    await thenReread(request, () => queryClient.invalidateQueries({ queryKey: rentalsKey }));
  }

  return {
    setControl: (control: MonthControl, choices: ControlChoices) =>
      done(
        answer(
          api.PUT("/api/properties/{id}/rentals/{rental_id}/month-control", {
            params: { path: { id, rental_id } },
            body: controlBody(control, choices),
          }),
        ),
      ),
    record: (month: MonthDetail, record: NewRecord, action_id: string) =>
      done(
        answer(
          api.POST("/api/properties/{id}/rentals/{rental_id}/months/{month}/records", {
            params: { path: at(month) },
            body: { action_id, ...versions(month), record: fromRecord(record) },
          }),
        ),
      ),
    changeAmounts: (month: MonthDetail, amounts: MonthAmounts, confirms_excess: boolean, action_id: string) =>
      done(
        answer(
          api.PUT("/api/properties/{id}/rentals/{rental_id}/months/{month}/amounts", {
            params: { path: at(month) },
            body: { action_id, ...versions(month), ...fromAmounts(amounts), confirms_excess },
          }),
        ),
      ),
    useContract: (month: MonthDetail) => {
      const { byContract } = month;
      if (!byContract) return Promise.resolve();
      const asked = { ...versions(month), ...fromAmounts(byContract) };
      return done(
        answer(
          api.POST("/api/properties/{id}/rentals/{rental_id}/months/{month}/contract-amounts", {
            params: { path: at(month) },
            body: { action_id: actionIdOf([month.month, asked]), ...asked },
          }),
        ),
      );
    },
    dismiss: (month: MonthDetail) =>
      done(
        answer(
          api.POST("/api/properties/{id}/rentals/{rental_id}/months/{month}/dismissal", {
            params: { path: at(month) },
            body: versions(month),
          }),
        ),
      ),
    undoDismissal: (month: MonthDetail) =>
      done(
        answer(
          api.DELETE("/api/properties/{id}/rentals/{rental_id}/months/{month}/dismissal", {
            params: { path: at(month), query: versions(month) },
          }),
        ),
      ),
    remove: (month: MonthDetail, record: MonthRecord) =>
      done(
        answer(
          api.DELETE("/api/properties/{id}/rentals/{rental_id}/months/{month}/records/{record_id}", {
            params: { path: { ...at(month), record_id: record.id }, query: versions(month) },
          }),
        ),
      ),
  };
}
