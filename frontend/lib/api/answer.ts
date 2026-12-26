import { ApiError } from "@/lib/api/client";

type Refusal = ConstructorParameters<typeof ApiError>[1];

// A route that answers with no body (204) leaves `Data` unknown and is refused here: its success would be read as an error.
type WithBody<Data> = unknown extends Data ? never : unknown;

export async function answer<Data>(request: Promise<{ data?: { data: Data }; error?: Refusal; response: Response }> & WithBody<Data>) {
  const { data, error, response } = await request;
  if (!data) throw new ApiError(response, error);
  return data.data;
}
