import { Delayed } from "@/components/shared/delayed";
import { Skeleton } from "@/components/ui/skeleton";

export function LoadingRows({ rows = 3 }: { rows?: number }) {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-2">
        <span className="sr-only">Carregando…</span>
        {Array.from({ length: rows }, (_, row) => (
          <Skeleton key={row} className="h-11 w-full" />
        ))}
      </div>
    </Delayed>
  );
}
