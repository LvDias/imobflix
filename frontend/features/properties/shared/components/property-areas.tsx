"use client";

import { ViewLink } from "@/components/shared/view-link";
import { useCurrentUser } from "@/lib/session";

export function PropertyAreas({
  active,
  lateRents,
}: {
  active: "properties" | "developments" | "rentals";
  lateRents?: React.ReactNode;
}) {
  const { data: user } = useCurrentUser();
  const hasDevelopments = user?.developments_enabled;
  const hasRentals = user?.rental_months_enabled && user.workspace?.permissions.includes("customer:document");
  if (!hasDevelopments && !hasRentals) return null;
  return (
    <nav aria-label="Partes de Imóveis" className="flex overflow-x-auto border-b">
      <ViewLink href="/imoveis" active={active === "properties"}>
        Imóveis
      </ViewLink>
      {/* Rents are of every week: on a phone the last of the three starts cut at the edge. */}
      {hasRentals && (
        <ViewLink href="/imoveis/alugueis" active={active === "rentals"}>
          <span>
            Aluguéis do mês
            {lateRents}
          </span>
        </ViewLink>
      )}
      {hasDevelopments && (
        <ViewLink href="/imoveis/empreendimentos" active={active === "developments"}>
          Empreendimentos
        </ViewLink>
      )}
    </nav>
  );
}
