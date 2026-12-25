"use client";

import { ViewLink } from "@/components/shared/view-link";
import { useCurrentUser } from "@/lib/session";

export function PropertyAreas({ active }: { active: "properties" | "developments" }) {
  if (!useCurrentUser().data?.developments_enabled) return null;
  return (
    <nav aria-label="Partes de Imóveis" className="flex border-b">
      <ViewLink href="/imoveis" active={active === "properties"}>
        Imóveis
      </ViewLink>
      <ViewLink href="/imoveis/empreendimentos" active={active === "developments"}>
        Empreendimentos
      </ViewLink>
    </nav>
  );
}
