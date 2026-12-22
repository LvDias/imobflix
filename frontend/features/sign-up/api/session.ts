import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

export class SignUpError extends ApiError {
  readonly retryAfter: number | undefined;
  readonly detail: components["schemas"]["ErrorDetail"] | undefined;

  constructor(response: Response, body?: components["schemas"]["ErrorBody"]) {
    super(response.status);
    this.retryAfter = Number(response.headers.get("Retry-After")) || undefined;
    this.detail = body?.error;
  }
}

export function useIsSignedIn() {
  return useQuery({
    queryKey: ["current-user"],
    queryFn: async () => {
      const { data, error, response } = await api.GET("/api/me");
      if (!data) throw new SignUpError(response, error);
      return data.data;
    },
  }).isSuccess;
}

export function replaceDocument(path: string) {
  window.location.replace(path);
}
