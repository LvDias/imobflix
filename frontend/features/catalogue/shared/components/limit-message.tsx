import { Clock } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import type { ApiError } from "@/lib/api/client";
import { isDailyLimit, limitText, type LimitOf } from "../text";

// Also of a tab that was asleep. The end counts from the refusal, and not from when Next shows the page again.
function useWaitPassed(error: ApiError) {
  const wait = useRef<{ of: ApiError; end: number }>(null);
  const [passed, setPassed] = useState<ApiError>();
  useEffect(() => {
    if (wait.current?.of !== error) wait.current = { of: error, end: Date.now() + (error.retryAfter ?? 0) * 1000 };
    const { end } = wait.current;
    const check = () => {
      if (Date.now() >= end) setPassed(error);
    };
    // Not one timer for the whole wait: 30 days do not fit in it.
    const timer = setInterval(check, 10_000);
    document.addEventListener("visibilitychange", check);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", check);
    };
  }, [error]);
  return passed === error;
}

// In place of what the limit refused. The one of a minute may be tried at any moment, and the others when their wait passes.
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
  const hasPassed = useWaitPassed(error);
  // The day in it is counted from the refusal too.
  const text = useMemo(() => limitText(error, of), [error, of]);
  return (
    <div role="alert" className="flex flex-col items-center gap-3 py-12 text-center">
      <Clock className="size-6 text-muted-foreground" aria-hidden />
      <p className="text-sm">{hasPassed ? "O limite já passou." : text}</p>
      {(hasPassed || !isDailyLimit(error)) && (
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
