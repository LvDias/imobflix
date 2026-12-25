"use client";

import Link from "next/link";
import { Button } from "@/components/ui/button";
import { useIsInAgency } from "@/features/customers/shared/api/use-ownership";
import { useCurrentUser } from "@/lib/session";
import { Section } from "./held-deals";

// The owner has no departure.
export function LeaveSection() {
  const { data: user } = useCurrentUser();
  const inAgency = useIsInAgency();
  if (!user?.departures_enabled || !inAgency || user.workspace?.role === "owner") return null;
  return (
    <Section title="Sair da imobiliária">
      <p className="text-sm">Antes de confirmar, você vê o que vai com você e o que fica.</p>
      <Button asChild variant="outline" className="h-11 w-full md:h-9 md:w-auto">
        <Link href="/configuracoes/membros/sair">Ver o que acontece</Link>
      </Button>
    </Section>
  );
}
