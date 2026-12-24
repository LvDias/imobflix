import { CircleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";

export function LoadFailure({
  children = "Não foi possível carregar.",
  retrying = false,
  onRetry,
  buttonRef,
}: {
  children?: React.ReactNode;
  retrying?: boolean;
  onRetry: () => void;
  buttonRef?: React.Ref<HTMLButtonElement>;
}) {
  return (
    <div role="alert" className="flex flex-wrap items-center gap-2 text-sm">
      <CircleAlert className="size-4 shrink-0 text-destructive" aria-hidden />
      {children}
      <Button
        ref={buttonRef}
        variant="outline"
        type="button"
        className="h-11 aria-disabled:opacity-50 md:h-9"
        aria-disabled={retrying}
        onClick={retrying ? undefined : onRetry}
      >
        {retrying ? "Tentando…" : "Tentar novamente"}
      </Button>
    </div>
  );
}
