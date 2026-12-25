"use client";

import { ArrowLeft } from "lucide-react";
import Link from "next/link";
import { useErasuresToAnswer } from "@/features/customers/shared/api/use-erasures";
import { useUnseenNotices } from "@/features/customers/shared/api/use-owner-notices";
import { useRequestsToAnswer } from "@/features/customers/shared/api/use-ownership-requests";
import { ViewLink } from "@/components/shared/view-link";

const withCount = (name: string, count = 0) => (count > 0 ? `${name} (${count})` : name);

export function BackToCustomers() {
  return (
    <Link
      href="/clientes"
      className="inline-flex min-h-11 items-center gap-1 rounded-md text-sm text-primary underline md:min-h-0"
    >
      <ArrowLeft className="size-4" aria-hidden />
      Clientes
    </Link>
  );
}

export function RequestsAndNotices({ active }: { active: "requests" | "notices" | "erasures" }) {
  const toAnswer = useRequestsToAnswer().data?.meta.total;
  const unseen = useUnseenNotices().data?.meta.total;
  const toErase = useErasuresToAnswer().data?.meta.total;
  return (
    <nav aria-label="Pedidos e avisos" className="flex flex-wrap border-b">
      <ViewLink href="/clientes/pedidos" active={active === "requests"}>
        {withCount("Pedidos", toAnswer)}
      </ViewLink>
      <ViewLink href="/clientes/avisos" active={active === "notices"}>
        {withCount("Avisos", unseen)}
      </ViewLink>
      <ViewLink href="/clientes/apagamentos" active={active === "erasures"}>
        {withCount("Apagar dados", toErase)}
      </ViewLink>
    </nav>
  );
}
