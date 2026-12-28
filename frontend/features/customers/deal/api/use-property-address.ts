import { useQuery } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Place = Pick<
  components["schemas"]["PropertyDto"],
  "zip_code" | "street" | "number" | "complement" | "block" | "unit" | "district" | "city" | "state"
>;
export type PropertyAddress = { [Part in keyof Place]: string | null | undefined };

// In an agency the API answers "not found" to who only sees what the team sees.
export function usePropertyAddress(id: string | undefined) {
  return useQuery({
    queryKey: ["customers", "property-address", id],
    queryFn: async ({ signal }): Promise<PropertyAddress> => {
      const params = { path: { id: String(id) } };
      const property = await answer(api.GET("/api/properties/{id}", { params, signal }));
      const { zip_code, street, number, complement, block, unit, district, city, state } = property;
      return { zip_code, street, number, complement, block, unit, district, city, state };
    },
    enabled: id !== undefined,
    gcTime: 0,
  });
}
