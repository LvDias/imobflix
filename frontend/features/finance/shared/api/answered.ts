import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Answer<Body> = { data?: Body; error?: components["schemas"]["ErrorBody"]; response: Response };

export async function answeredBody<Body>(request: Promise<Answer<Body>>) {
  const { data, error, response } = await request;
  if (!data) throw new ApiError(response, error);
  return data;
}

export async function answered<Data>(request: Promise<Answer<{ data: Data }>>) {
  return (await answeredBody(request)).data;
}
