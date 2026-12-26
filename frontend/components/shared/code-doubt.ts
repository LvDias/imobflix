import { ApiError } from "@/lib/api/client";
import { failureText, maybeDone } from "./failure-text";
import { isUnconfirmed } from "./form-sheet";

// Asking for a code again sends another one, which ends the one before: without an answer, nobody knows whether one is on its way.
// A 502 says that the service refused it: each screen has its own text for that.
export function codeFailure(error: Error, next: string) {
  const notSent = error instanceof ApiError && error.status === 502;
  return isUnconfirmed(error) && !notSent ? maybeDone(error, "o código foi enviado", next) : failureText(error);
}

export const afterResend = "veja se ele chegou antes de pedir outro: só o último código vale";
export const inFirstStep = "toque de novo em Enviar código; se chegar mais de um, use o último";
