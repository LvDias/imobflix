"use client";

import { ErrorState } from "./error-state";
import { PageHeader } from "./page-header";

export function RouteError({ retry }: { error: unknown; retry: () => void }) {
  return (
    <div className="space-y-6">
      <PageHeader title="Algo deu errado" />
      <ErrorState description="Ocorreu um erro inesperado nesta página." onRetry={retry} />
    </div>
  );
}
