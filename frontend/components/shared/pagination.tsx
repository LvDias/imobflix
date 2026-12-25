import { ChevronLeft, ChevronRight } from "lucide-react";
import { Button } from "@/components/ui/button";

export function Pagination({
  page,
  totalPages,
  total,
  onPageChange,
}: {
  page: number;
  totalPages: number;
  total: number;
  onPageChange: (page: number) => void;
}) {
  return (
    <div className="flex flex-col items-center gap-3 md:flex-row md:justify-between">
      <p aria-live="polite" className="text-sm text-muted-foreground tabular-nums">
        Página {page} de {totalPages} · {total} {total === 1 ? "registro" : "registros"}
      </p>
      <div className="flex flex-wrap justify-center gap-2">
        <Button variant="outline" className="h-11 md:h-9" disabled={page <= 1} onClick={() => onPageChange(page - 1)}>
          <ChevronLeft aria-hidden />
          Anterior
        </Button>
        <Button
          variant="outline"
          className="h-11 md:h-9"
          disabled={page >= totalPages}
          onClick={() => onPageChange(page + 1)}
        >
          Próxima
          <ChevronRight aria-hidden />
        </Button>
      </div>
    </div>
  );
}
