"use client";

import { ViewLink } from "@/components/shared/view-link";
import { useCurrentUser } from "@/lib/session";

export function PropertyAreas({ active }: { active: "properties" | "rentals" }) {
  const { data: user } = useCurrentUser();
  if (!user?.rental_months_enabled || !user.workspace?.permissions.includes("customer:document")) return null;
  return (
    <nav aria-label="Partes de Imóveis" className="flex overflow-x-auto border-b">
      <ViewLink href="/imoveis" active={active === "properties"}>
        Imóveis
      </ViewLink>
      <ViewLink href="/imoveis/alugueis" active={active === "rentals"}>
        Aluguéis do mês
      </ViewLink>
    </nav>
  );
}
