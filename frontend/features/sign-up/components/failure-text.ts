import { actionForbidden, submitFailed, tooManyAttempts } from "@/components/shared/messages";
import { SignUpError } from "../api/session";

export function failureText(error: Error) {
  if (!(error instanceof SignUpError)) return submitFailed;
  if (error.status === 403) return actionForbidden;
  if (error.status === 422) return error.detail?.message ?? submitFailed;
  if (error.status !== 429) return submitFailed;
  if (error.detail && error.detail.code !== "rate_limited") return error.detail.message;
  return tooManyAttempts(error.retryAfter);
}

export function focusOnMount(node: HTMLElement | null) {
  node?.focus();
}
