"use client";

import { ErrorState } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";

export default function Error({ retry }: { error: unknown; retry: () => void }) {
  return (
    <div className="space-y-6">
      <PageHeader title="Algo deu errado" />
      <ErrorState description="Ocorreu um erro inesperado nesta página." onRetry={retry} />
    </div>
  );
}
