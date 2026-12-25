import { Lock, TriangleAlert } from "lucide-react";
import { useEffectEvent, useLayoutEffect, useState } from "react";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert, QuietAlert } from "@/components/shared/form-alert";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { formatDay } from "./dates";

type Hold = components["schemas"]["DealHoldDto"];

export const leavingChanged = "O que sai da imobiliária mudou. Confira e confirme de novo.";

export const isLeavingRefusal = (error: unknown) =>
  error instanceof ApiError &&
  error.status === 422 &&
  ["confirms_customer_leaves", "confirms_deal_leaves", "confirms_property_leaves"].includes(error.detail?.field ?? "");

// Only what the page showed: the API refuses when something else leaves.
export const confirmsLeaving = (hold: Hold | null | undefined) => ({
  ...(hold?.customer_leaves && { confirms_customer_leaves: true }),
  ...(hold?.deal_leaves && { confirms_deal_leaves: true }),
  ...(hold?.property_leaves && { confirms_property_leaves: true }),
});

// A customer or a property goes: no page may keep what it read of them.
export const takesData = (hold: Hold | null | undefined) => Boolean(hold?.customer_leaves || hold?.property_leaves);

export function HeldBadge({ until }: { until: string | null | undefined }) {
  if (!until) return null;
  return (
    <Badge variant="outline">
      <Lock aria-hidden />
      <span>
        Retido até <time dateTime={until}>{formatDay(until)}</time>
      </span>
    </Badge>
  );
}

export function HoldNotice({ until, action, children }: { until: string; action?: React.ReactNode; children: React.ReactNode }) {
  return (
    <Alert role="note">
      <Lock aria-hidden />
      <AlertDescription className="block text-foreground wrap-anywhere">
        <strong className="font-semibold">
          Retido até o fim do dia <time dateTime={until}>{formatDay(until)}</time>.
        </strong>{" "}
        {children}
        {action}
      </AlertDescription>
    </Alert>
  );
}

export const leavingKey = (hold: Hold | null | undefined) =>
  hold
    ? JSON.stringify([
        hold.customer_leaves,
        hold.deal_leaves,
        hold.property_leaves,
        hold.leaves_outside_deal,
        hold.leaving_contact_ids.toSorted(),
      ])
    : "";

type LeavingChanges = {
  // The times that the warning is new and takes the focus.
  changes: number;
  // New after a failure, which has the focus.
  isQuiet: boolean;
};
const unchanged: LeavingChanges = { changes: 0, isQuiet: false };

// What leaves changed after it was shown, by a read (`key`) or by a refusal of the API (`say`). What was said is over when
// the form is sent (`forget`). What a read brings while it is on its way is said only if the sending fails.
export function useLeavingChanges(key: string | undefined, isSending: boolean) {
  const [seen, setSeen] = useState(key);
  const [shown, setShown] = useState(unchanged);
  const [waiting, setWaiting] = useState<"none" | "changed" | "said">("none");
  if (isSending && waiting === "none" && key !== undefined && key !== seen) setWaiting("changed");
  if (!isSending && (waiting !== "none" || (key !== undefined && key !== seen))) {
    setWaiting("none");
    if (key !== undefined && key !== seen) {
      setSeen(key);
      if (seen !== undefined && waiting === "none") setShown(({ changes }) => ({ changes: changes + 1, isQuiet: false }));
      if (seen !== undefined && waiting === "changed") setShown({ changes: 0, isQuiet: true });
    }
  }
  const forget = () => setShown(unchanged);
  // Whoever comes back to the page is told again only of what changed meanwhile.
  const leave = useEffectEvent(forget);
  useLayoutEffect(() => () => leave(), []);
  return {
    shown,
    forget,
    say() {
      setShown(({ changes }) => ({ changes: changes + 1, isQuiet: false }));
      setWaiting("said");
    },
  };
}

export function LeavingWarning({
  id,
  shown: { changes, isQuiet },
  children,
}: {
  id: string;
  shown: LeavingChanges;
  children?: React.ReactNode;
}) {
  return (
    <>
      <QuietAlert>{isQuiet && leavingChanged}</QuietAlert>
      <div key={changes} ref={changes > 0 ? focusOnMount : undefined} tabIndex={-1} className="space-y-3 empty:hidden">
        {changes > 0 && <FormAlert>{leavingChanged}</FormAlert>}
        {children && (
          <Alert role="note" id={id}>
            <TriangleAlert className="text-warning!" aria-hidden />
            <AlertDescription className="block text-foreground wrap-anywhere">{children}</AlertDescription>
          </Alert>
        )}
      </div>
    </>
  );
}
