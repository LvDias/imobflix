import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { ApiError } from "@/lib/api/client";

export const propertyOverviewKey = (id: string) => ["properties", "record", id, "overview"];

// A change refused may mean that somebody else is the captor now, and the overview says so. An individual account has none
// to read.
export async function rereadOverviewIfRefused<Data>(queryClient: QueryClient, id: string, request: Promise<Data>) {
  try {
    return await request;
  } catch (error) {
    if (error instanceof ApiError && (error.status === 403 || error.status === 404)) {
      // After the form knows that it was refused: while it still sends, nobody says that what was typed is gone.
      setTimeout(() => void queryClient.invalidateQueries({ queryKey: propertyOverviewKey(id), exact: true }));
    }
    throw error;
  }
}

// For a write in a part of a property, which is read again also after a refusal: it often means that something changed
// meanwhile. The property itself waits, then, until the form knows that it was refused, as above.
export async function rereadPropertyAfter<Data>(queryClient: QueryClient, part: QueryKey, request: Promise<Data>) {
  const rereadProperty = () => void queryClient.invalidateQueries({ queryKey: ["properties"] });
  let data: Data;
  try {
    data = await request;
  } catch (error) {
    await queryClient.invalidateQueries({ queryKey: part });
    setTimeout(rereadProperty);
    throw error;
  }
  rereadProperty();
  await queryClient.invalidateQueries({ queryKey: part });
  return data;
}
