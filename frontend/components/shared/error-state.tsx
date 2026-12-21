"use client";

import { CircleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";

export function ErrorState({
  title = "Não foi possível carregar",
  description,
  onRetry,
  retrying = false,
}: {
  title?: string;
  description: string;
  onRetry?: () => void;
  retrying?: boolean;
}) {
  return (
    <div role="alert" className="flex flex-col items-center gap-2 py-12 text-center">
      <CircleAlert className="size-6 text-destructive" aria-hidden />
      <p className="text-base font-semibold">{title}</p>
      <p className="text-sm text-muted-foreground">{description}</p>
      {onRetry && (
        <Button variant="outline" className="mt-2 h-11 md:h-9" onClick={onRetry} disabled={retrying}>
          {retrying ? "Tentando…" : "Tentar novamente"}
        </Button>
      )}
    </div>
  );
}
