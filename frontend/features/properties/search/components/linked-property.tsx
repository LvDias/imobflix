"use client";

import Link from "next/link";
import { StatusBadge } from "@/components/shared/status-badge";
import { useInAgency, useProperty, usePropertyOverview } from "../../shared/api/use-properties";
import { statuses } from "../../shared/options";

// Only the code while the title loads, or when it does not come.
export function LinkedProperty({ id, code }: { id: string; code: string }) {
  const inAgency = useInAgency();
  const record = useProperty(id, !inAgency);
  const overview = usePropertyOverview(id, inAgency);
  const { data: property } = inAgency ? overview : record;
  return (
    <div className="space-y-1">
      <Link href={`/imoveis/${id}`} className="font-semibold text-primary underline wrap-anywhere">
        {property?.title ?? code}
      </Link>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        {property && <span className="text-muted-foreground tabular-nums">{code}</span>}
        {property && <StatusBadge status={statuses[property.status]} />}
      </div>
    </div>
  );
}
