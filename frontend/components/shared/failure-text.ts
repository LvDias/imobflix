import { ApiError } from "@/lib/api/client";
import { TermsOutdatedError } from "@/lib/api/send";
import { actionForbidden, checkConnection, ourFailure, recordGone, serverFailed, submitFailed, termsChanged, termsWaiting, tooManyAttempts } from "./messages";

// Also of a form that reads something before it saves.
export const isTermsOutdated = (error: unknown) =>
  error instanceof TermsOutdatedError || (error instanceof ApiError && error.detail?.code === "terms_outdated");

// Somebody changed the data first: only reading it again helps.
export const isStale = (error: Error) =>
  error instanceof ApiError && error.status === 409 && !["refused", "server_full", "dashboard_limit"].includes(error.detail?.code ?? "");

export function failureText(error: Error) {
  if (isTermsOutdated(error)) return termsChanged;
  if (!(error instanceof ApiError)) return submitFailed;
  if (error.status === 403) return actionForbidden;
  if (error.status === 404) return recordGone;
  const saysWhy = error.status === 422 || ["refused", "body_too_slow", "server_busy", "server_full", "dashboard_limit"].includes(error.detail?.code ?? "");
  if (saysWhy) return error.detail?.message ?? serverFailed;
  if (error.status !== 429) return serverFailed;
  if (error.detail && error.detail.code !== "rate_limited") return error.detail.message;
  return tooManyAttempts(error.retryAfter);
}

// For the `unconfirmed` of `SaveFailure`, with the form in sight. `next` starts with what to do: "toque de novo em Salvar".
export function maybeDone(error: unknown, what: string, next: string) {
  const advice = error instanceof ApiError ? next.charAt(0).toUpperCase() + next.slice(1) : `Verifique sua conexão e ${next}`;
  return `Não deu para confirmar se ${what}. ${advice}.`;
}

// Only for a form that sends the code of `useActionId`, which is what keeps this promise.
export const sendAgain = (button: string, result: string) => `toque de novo em ${button}, sem mudar nada: ${result}`;

// Only a request without an answer is about the connection.
export function retryAdvice(error: Error | null) {
  if (isTermsOutdated(error)) return termsWaiting;
  return error instanceof ApiError ? ourFailure : checkConnection;
}

export function focusOnMount(node: HTMLElement | null) {
  // Safari only scrolls to an element that already has a layout, and this one was just inserted.
  node?.getBoundingClientRect();
  node?.focus();
}
