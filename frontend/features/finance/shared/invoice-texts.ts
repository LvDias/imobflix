import { failureText } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";
import { nothingSaved, recordGone } from "./messages";

export const isRefusal = (error: unknown) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code === "refused";

export function actionFailure(error: Error) {
  if (!(error instanceof ApiError)) return failureText(error);
  if (error.status === 404) return recordGone;
  if (error.status !== 409) return failureText(error);
  return isRefusal(error) && error.detail ? error.detail.message : nothingSaved;
}
