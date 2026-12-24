"use client";

import Link from "next/link";
import { Card } from "@/components/ui/card";
import { ApiError } from "@/lib/api/client";
import { useMyDepartures } from "../api/use-record";

// Only who left an agency sees it. A failed read shows it, because a term may be running.
export function MyDeparturesCard() {
  const { data, error } = useMyDepartures(1);
  if (error instanceof ApiError && error.status === 404) return null;
  if (!error && !data?.meta.total) return null;
  return (
    <Card className="gap-2 p-4">
      <h2 className="text-base font-semibold">Suas saídas</h2>
      <p className="text-sm text-muted-foreground">Imobiliárias de que você saiu e o que ficou pendente.</p>
      <Link
        href="/configuracoes/seguranca/saidas"
        className="inline-flex min-h-11 items-center self-start text-sm text-primary underline md:min-h-0"
      >
        Ver saídas
      </Link>
    </Card>
  );
}
