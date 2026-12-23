"use client";

import Link from "next/link";
import { Card } from "@/components/ui/card";
import { useAcceptedRules } from "../api/use-agency-rule";

// Most people never joined an agency: only who did sees it. A failed read shows it, so that it never hides a rule.
export function AcceptedRulesCard() {
  const { data, isError } = useAcceptedRules(1);
  if (!isError && !data?.meta.total) return null;
  return (
    <Card className="gap-2 p-4">
      <h2 className="text-base font-semibold">Regras que aceitei</h2>
      <p className="text-sm text-muted-foreground">As regras das imobiliárias em que você entrou.</p>
      <Link
        href="/configuracoes/seguranca/regras-aceitas"
        className="inline-flex min-h-11 items-center self-start text-sm text-primary underline md:min-h-0"
      >
        Ver regras
      </Link>
    </Card>
  );
}
