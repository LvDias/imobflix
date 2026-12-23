import { ApiError } from "@/lib/api/client";
import { actionForbidden, recordGone, submitFailed, tooManyAttempts } from "./messages";

export function failureText(error: Error) {
  if (!(error instanceof ApiError)) return submitFailed;
  if (error.status === 403) return actionForbidden;
  if (error.status === 404) return recordGone;
  if (error.status === 422 || error.detail?.code === "refused") return error.detail?.message ?? submitFailed;
  if (error.status !== 429) return submitFailed;
  if (error.detail && error.detail.code !== "rate_limited") return error.detail.message;
  return tooManyAttempts(error.retryAfter);
}

export function focusOnMount(node: HTMLElement | null) {
  node?.focus();
}
