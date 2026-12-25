"use client";

import { ViewLink } from "@/components/shared/view-link";
import { useCurrentUser } from "@/lib/session";

export function PropertyAreas({ active }: { active: "properties" | "developments" | "rentals" }) {
  const { data: user } = useCurrentUser();
  const hasDevelopments = user?.developments_enabled;
  const hasRentals = user?.rental_months_enabled && user.workspace?.permissions.includes("customer:document");
  if (!hasDevelopments && !hasRentals) return null;
  return (
    <nav aria-label="Partes de Imóveis" className="flex overflow-x-auto border-b">
      <ViewLink href="/imoveis" active={active === "properties"}>
        Imóveis
      </ViewLink>
      {hasDevelopments && (
        <ViewLink href="/imoveis/empreendimentos" active={active === "developments"}>
          Empreendimentos
        </ViewLink>
      )}
      {hasRentals && (
        <ViewLink href="/imoveis/alugueis" active={active === "rentals"}>
          Aluguéis do mês
        </ViewLink>
      )}
    </nav>
  );
}
