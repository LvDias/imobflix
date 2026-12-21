import type { Metadata } from "next";
import Link from "next/link";
import { ChevronRight, ScrollText } from "lucide-react";
import { Card } from "@/components/ui/card";
import { PageHeader } from "@/components/shared/page-header";

export const metadata: Metadata = { title: "Configurações" };

export default function Page() {
  return (
    <div className="space-y-6">
      <PageHeader title="Configurações" />
      <Card className="gap-0 py-0">
        <ul>
          <li>
            <Link
              href="/configuracoes/auditoria"
              className="flex min-h-14 items-center gap-3 rounded-lg px-4 py-2 hover:bg-accent"
            >
              <ScrollText className="size-5 shrink-0 text-muted-foreground" aria-hidden />
              <span className="flex-1">
                <span className="block font-semibold">Auditoria</span>
                <span className="block text-sm text-muted-foreground">
                  Histórico de alterações feitas na conta, por quem e por qual canal.
                </span>
              </span>
              <ChevronRight className="size-5 shrink-0 text-muted-foreground" aria-hidden />
            </Link>
          </li>
        </ul>
      </Card>
    </div>
  );
}
