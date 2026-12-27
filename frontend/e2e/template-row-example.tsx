"use client";

import { useQuery } from "@tanstack/react-query";
import { mySiteQuery } from "@/features/broker-site/templates/api";
import { TemplateRow } from "@/features/broker-site/templates/template-row";

// The row of "Meu site", while that page does not exist.
export function TemplateRowExample() {
  const { data: site } = useQuery(mySiteQuery);
  return (
    <div className="mx-auto max-w-2xl space-y-6 p-4">
      <h1 className="text-xl font-semibold">Meu site</h1>
      {site && <TemplateRow site={site} />}
    </div>
  );
}
