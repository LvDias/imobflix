import { ApiError } from "@/lib/api/client";

type Refusal = ConstructorParameters<typeof ApiError>[1];

export async function answer<Data>(request: Promise<{ data?: { data: Data }; error?: Refusal; response: Response }>) {
  const { data, error, response } = await request;
  if (!data) throw new ApiError(response, error);
  return data.data;
}
