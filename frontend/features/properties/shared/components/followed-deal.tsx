import { formatDay, localDateTime } from "@/components/shared/dates";
import { simpleStages } from "@/components/shared/simple-stage";
import { StatusBadge } from "@/components/shared/status-badge";
import type { FollowedDeal } from "../api/use-followed-deals";

// Without a link, and without who looks after the deal.
export function FollowedDealText({ deal: { customer_name, since, stage } }: { deal: FollowedDeal }) {
  const hasEnded = stage === "closed" || stage === "not_advanced";
  return (
    <>
      <p className="wrap-anywhere">{customer_name ?? "Cliente"}</p>
      <p className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <StatusBadge status={simpleStages[stage]} />{" "}
        {since && (
          <span className="text-muted-foreground tabular-nums">
            {hasEnded ? "em" : "desde"} {formatDay(localDateTime(since).date)}
          </span>
        )}
      </p>
    </>
  );
}
