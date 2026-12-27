import { Clock } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { ApiError } from "@/lib/api/client";
import { isDailyLimit, limitText, type LimitOf } from "../text";

// In place of what the limit refused. Only the limit of a minute has something to try again.
export function LimitMessage({
  error,
  of,
  retrying = false,
  onRetry,
}: {
  error: ApiError;
  of: LimitOf;
  retrying?: boolean;
  onRetry: () => void;
}) {
  return (
    <div role="alert" className="flex flex-col items-center gap-3 py-12 text-center">
      <Clock className="size-6 text-muted-foreground" aria-hidden />
      <p className="text-sm">{limitText(error, of)}</p>
      {!isDailyLimit(error) && (
        <Button
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          aria-disabled={retrying}
          onClick={retrying ? undefined : onRetry}
        >
          {retrying ? "Tentando…" : "Tentar novamente"}
        </Button>
      )}
    </div>
  );
}
