import { useQuery } from "@tanstack/react-query";
import { answer } from "@/lib/api/answer";
import { api } from "@/lib/api/client";
import { propertiesKey, type Property } from "../../shared/api/use-properties";
import { hasRent } from "../../shared/options";

// A rental in force holds the status. Without an answer it is false, and the API refuses what it has to.
export function useIsRented({ id, purpose, version }: Property) {
  const { data } = useQuery({
    queryKey: [...propertiesKey, "rental-situation", id, version],
    queryFn: ({ signal }) =>
      answer(api.GET("/api/properties/{id}/rentals/situation", { params: { path: { id } }, signal })),
    enabled: hasRent(purpose),
  });
  return data?.is_rented === true;
}
