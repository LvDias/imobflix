import createClient from "openapi-fetch";
import type { paths } from "./schema";

export class ApiError extends Error {
  constructor(readonly status: number) {
    super(`API responded ${status}`);
  }
}

export const api = createClient<paths>({
  baseUrl: typeof window === "undefined" ? undefined : window.location.origin,
  fetch: (request) => globalThis.fetch(request),
});
