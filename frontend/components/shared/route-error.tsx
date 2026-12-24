"use client";

import { Button } from "@/components/ui/button";
import { ErrorState } from "./error-state";
import { PageHeader } from "./page-header";

export function RouteError({ retry }: { error: unknown; retry: () => void }) {
  return (
    <div className="space-y-6">
      <PageHeader title="Algo deu errado" />
      <ErrorState description="Ocorreu um erro inesperado nesta página." onRetry={retry} />
      <div className="text-center">
        <Button asChild variant="outline" className="h-11 md:h-9">
          {/* Not a Link: the page is read again from the server, without what broke. */}
          {/* eslint-disable-next-line @next/next/no-html-link-for-pages */}
          <a href="/">Ir para o Início</a>
        </Button>
      </div>
    </div>
  );
}
