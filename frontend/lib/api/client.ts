import createClient from "openapi-fetch";
import type { components, paths } from "./schema";
import { send } from "./send";

type ErrorBody = components["schemas"]["ErrorBody"];

export class ApiError extends Error {
  readonly status: number;
  readonly retryAfter: number | undefined;
  readonly detail: ErrorBody["error"] | undefined;

  constructor(response: Response, body?: ErrorBody) {
    super(`API responded ${response.status}`);
    this.status = response.status;
    this.retryAfter = Number(response.headers.get("Retry-After")) || undefined;
    this.detail = body?.error;
  }
}

export const api = createClient<paths>({
  baseUrl: typeof window === "undefined" ? undefined : window.location.origin,
  fetch: send,
});
