import { Delayed } from "@/components/shared/delayed";
import { Skeleton } from "@/components/ui/skeleton";

export function LoadingBoard() {
  return (
    <Delayed>
      <div aria-busy="true" className="flex gap-3 overflow-hidden">
        <span className="sr-only">Carregando…</span>
        {Array.from({ length: 4 }, (_, column) => (
          <div key={column} className="w-[85%] shrink-0 space-y-2 rounded-lg bg-muted p-2 md:w-72">
            <Skeleton className="h-6 w-1/2 bg-background" />
            {Array.from({ length: 3 }, (_, card) => (
              <Skeleton key={card} className="h-36 w-full bg-background" />
            ))}
          </div>
        ))}
      </div>
    </Delayed>
  );
}
