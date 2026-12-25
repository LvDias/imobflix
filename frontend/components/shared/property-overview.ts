import type { QueryClient } from "@tanstack/react-query";
import { ApiError } from "@/lib/api/client";

export const propertyOverviewKey = (id: string) => ["properties", "record", id, "overview"];

// A change refused may mean that somebody else is the captor now, and the overview says so. An individual account has none
// to read.
export async function rereadOverviewIfRefused<Data>(queryClient: QueryClient, id: string, request: Promise<Data>) {
  try {
    return await request;
  } catch (error) {
    if (error instanceof ApiError && (error.status === 403 || error.status === 404)) {
      void queryClient.invalidateQueries({ queryKey: propertyOverviewKey(id), exact: true });
    }
    throw error;
  }
}
