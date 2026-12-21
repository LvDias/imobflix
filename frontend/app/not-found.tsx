import type { Metadata } from "next";
import Link from "next/link";
import { FileQuestion } from "lucide-react";
import { Button } from "@/components/ui/button";
import { AppShell } from "@/components/shared/app-shell";
import { EmptyState } from "@/components/shared/empty-state";
import { PageHeader } from "@/components/shared/page-header";

export const metadata: Metadata = { title: "Página não encontrada" };

export default function NotFound() {
  return (
    <AppShell>
      <div className="space-y-6">
        <PageHeader title="Página não encontrada" />
        <EmptyState
          icon={FileQuestion}
          title="Página não encontrada"
          description="O endereço pode estar errado ou a página foi removida."
          action={
            <Button asChild className="h-11 md:h-9">
              <Link href="/">Ir para o Início</Link>
            </Button>
          }
        />
      </div>
    </AppShell>
  );
}
