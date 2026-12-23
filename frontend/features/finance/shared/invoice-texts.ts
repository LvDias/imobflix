import { failureText } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";
import type { InvoicePeriod } from "./api/entry-invoice";
import { nothingSaved, recordGone } from "./messages";
import { periodLabel } from "./periods";

export const shortDate = (date: string) => date.split("-").reverse().join("/");

export function invoiceName({ due_on }: Pick<InvoicePeriod, "due_on">) {
  const [year, month] = due_on.split("-").map(Number);
  return `fatura de ${periodLabel({ year, month, wholeYear: false })}`;
}

export const invoiceDays = ({ closing_on, due_on }: InvoicePeriod) =>
  `Fecha em ${shortDate(closing_on)} · ${`Vence em ${shortDate(due_on)}`.replaceAll(" ", "\u00a0")}`;

export const isRefusal = (error: unknown) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code === "refused";

export function actionFailure(error: Error) {
  if (!(error instanceof ApiError)) return failureText(error);
  if (error.status === 404) return recordGone;
  if (error.status !== 409) return failureText(error);
  return isRefusal(error) && error.detail ? error.detail.message : nothingSaved;
}
