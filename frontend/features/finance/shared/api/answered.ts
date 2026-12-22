import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Answer<Data> = { data?: { data: Data }; error?: components["schemas"]["ErrorBody"]; response: Response };

export async function answered<Data>(request: Promise<Answer<Data>>) {
  const { data, error, response } = await request;
  if (!data) throw new ApiError(response, error);
  return data.data;
}
