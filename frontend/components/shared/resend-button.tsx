"use client";

import { useCallback, useState, useSyncExternalStore } from "react";
import { cn } from "cn";
import { Button } from "@/components/ui/button";

const secondsUntil = (time: number) => Math.max(0, Math.ceil((time - Date.now()) / 1000));

export function ResendButton({
  availableAt,
  onResend,
  className,
}: {
  availableAt: number;
  onResend: () => void;
  className?: string;
}) {
  const subscribe = useCallback(
    (onTick: () => void) => {
      const id = setInterval(() => {
        onTick();
        if (secondsUntil(availableAt) === 0) clearInterval(id);
      }, 250);
      return () => clearInterval(id);
    },
    [availableAt],
  );
  const seconds = useSyncExternalStore(
    subscribe,
    () => secondsUntil(availableAt),
    () => 0,
  );
  const waiting = seconds > 0;
  const [hasWaited, setHasWaited] = useState(waiting);
  if (waiting && !hasWaited) setHasWaited(true);

  return (
    <>
      <Button
        type="button"
        variant="outline"
        aria-disabled={waiting}
        className={cn("h-11 tabular-nums aria-disabled:text-muted-foreground", className)}
        onClick={() => {
          if (!waiting) onResend();
        }}
      >
        {waiting ? (
          <>
            <span aria-hidden>
              Reenviar em {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")}
            </span>
            <span className="sr-only">Reenviar código, disponível em instantes</span>
          </>
        ) : (
          "Reenviar código"
        )}
      </Button>
      <span role="status" className="sr-only">
        {hasWaited && !waiting && "Você já pode pedir um novo código."}
      </span>
    </>
  );
}
