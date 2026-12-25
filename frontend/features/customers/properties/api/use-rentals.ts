import { keepPreviousData, useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { answer } from "@/features/customers/shared/api/answer";
import { api, ApiError } from "@/lib/api/client";
import { joinPages, pages } from "@/lib/api/pages";
import type { components } from "@/lib/api/schema";
import type { Property } from "./use-property";

type Schemas = components["schemas"];

export type RentalProperty = Pick<
  Schemas["PropertyDto"],
  "id" | "code" | "version" | "listing" | "purpose" | "status" | "rent_cents" | "condominium_fee_cents" | "property_tax_cents" | "property_tax_period"
>;
export type Rental = Schemas["PropertyRentalDto"];
export type RentalTerms = Schemas["PropertyRentalTerms"];
export type RentalManagement = Schemas["PropertyRentalManagementDto"];
export type RentalSituation = Schemas["PropertyRentalSituationDto"];
export type RentAdjustment = Schemas["AdjustPropertyRentalBody"];
export type RentalCorrection = Schemas["CorrectPropertyRentalBody"];
export type RentalEnding = Schemas["EndPropertyRentalBody"];
export type RentalChange = Schemas["PropertyRentalChangeDto"];

export const rentalsKey = ["customers", "property-rentals"];

export function useRentals(id: string, enabled = true) {
  return useInfiniteQuery({
    queryKey: [...rentalsKey, id, "list"],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/{id}/rentals", {
        params: { path: { id }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: (loaded) => ({ ...joinPages(loaded), can_register: loaded.pages.at(-1)?.can_register === true }),
    enabled,
    ...keptForReturn,
  });
}

// The version is in the key because the status of the property follows its rental.
export function useRentalSituation({ id, version }: Property) {
  return useQuery({
    queryKey: [...rentalsKey, id, "situation", version],
    queryFn: ({ signal }) =>
      answer(api.GET("/api/properties/{id}/rentals/situation", { params: { path: { id } }, signal })),
    placeholderData: keepPreviousData,
  });
}

export function useRentalChanges(id: string, rental_id: string) {
  return useInfiniteQuery({
    queryKey: [...rentalsKey, id, "changes", rental_id],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/properties/{id}/rentals/{rental_id}/changes", {
        params: { path: { id, rental_id }, query: { page: pageParam } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    // The API gives these rows no id.
    select: (loaded) =>
      joinPages({
        pages: loaded.pages.map(({ data, meta }) => ({
          meta,
          data: data.map((row) => ({ ...row, id: `${row.changed_at} ${row.kind}` })),
        })),
      }),
  });
}

// A calculation of the API that saves nothing. Out of rentalsKey: read again after the ending, it would be refused.
export function usePenalty(
  id: string,
  { id: rental_id, version }: Rental,
  asked: Schemas["PreviewPropertyRentalPenaltyBody"] | undefined,
) {
  return useQuery({
    queryKey: ["customers", "property-rental-penalty", id, rental_id, version, asked],
    queryFn: ({ signal }) =>
      answer(
        api.POST("/api/properties/{id}/rentals/{rental_id}/penalty-previews", {
          params: { path: { id, rental_id } },
          body: asked!,
          signal,
        }),
      ),
    enabled: Boolean(asked),
    gcTime: 0,
  });
}

export function useRentalWrites(id: string) {
  const queryClient = useQueryClient();

  // Also after a refusal: it often means that something changed meanwhile.
  async function done(request: Promise<unknown>) {
    try {
      await request;
    } finally {
      void queryClient.invalidateQueries({ queryKey: ["properties"] });
      await queryClient.invalidateQueries({ queryKey: rentalsKey });
    }
  }

  return {
    register: (action_id: string, property_version: number, terms: RentalTerms) =>
      done(
        answer(
          api.POST("/api/properties/{id}/rentals", {
            params: { path: { id }, query: { action_id } },
            body: { property_version, terms },
          }),
        ),
      ),
    correct: (rental_id: string, body: RentalCorrection) =>
      done(answer(api.PUT("/api/properties/{id}/rentals/{rental_id}", { params: { path: { id, rental_id } }, body }))),
    adjust: (rental_id: string, body: RentAdjustment) =>
      done(
        answer(
          api.POST("/api/properties/{id}/rentals/{rental_id}/adjustments", { params: { path: { id, rental_id } }, body }),
        ),
      ),
    undoAdjustment: ({ id: rental_id, version }: Rental, adjustment_id: string) =>
      done(
        answer(
          api.DELETE("/api/properties/{id}/rentals/{rental_id}/adjustments/{adjustment_id}", {
            params: { path: { id, rental_id, adjustment_id }, query: { version } },
          }),
        ),
      ),
    // Null goes on without an end.
    changeEnd: ({ id: rental_id, version }: Rental, ends_on: string | null) =>
      done(
        answer(
          api.PUT("/api/properties/{id}/rentals/{rental_id}/end", {
            params: { path: { id, rental_id } },
            body: { version, ends_on, has_no_end: ends_on === null },
          }),
        ),
      ),
    end: (rental_id: string, body: RentalEnding) =>
      done(
        answer(api.POST("/api/properties/{id}/rentals/{rental_id}/ending", { params: { path: { id, rental_id } }, body })),
      ),
    // Of one registered by mistake: nothing brings it back.
    remove: ({ id: rental_id, version }: Rental) =>
      done(
        api
          .DELETE("/api/properties/{id}/rentals/{rental_id}", {
            params: { path: { id, rental_id }, query: { version } },
          })
          .then(({ error, response }) => {
            if (!response.ok) throw new ApiError(response, error);
          }),
      ),
    undoEnding: ({ id: rental_id, version }: Rental) =>
      done(
        answer(
          api.DELETE("/api/properties/{id}/rentals/{rental_id}/ending", {
            params: { path: { id, rental_id }, query: { version } },
          }),
        ),
      ),
    putOnMarket: (version: number) =>
      done(
        answer(api.PUT("/api/properties/{id}/status", { params: { path: { id } }, body: { version, status: "available" } })),
      ),
  };
}
