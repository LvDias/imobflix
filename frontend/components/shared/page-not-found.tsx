import Link from "next/link";
import { FileQuestion } from "lucide-react";
import { Button } from "@/components/ui/button";
import { EmptyState } from "./empty-state";
import { PageHeader } from "./page-header";

export function PageNotFound() {
  return (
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
  );
}
