import { SearchX } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";

export function resultText(total: number) {
  if (total === 0) return "Nenhum negócio encontrado.";
  return `${total} ${total === 1 ? "negócio encontrado" : "negócios encontrados"}.`;
}

export function NothingFound({ onClear }: { onClear: () => void }) {
  return (
    <EmptyState
      icon={SearchX}
      title="Nada encontrado com estes filtros"
      description="Confira a busca ou tire algum filtro."
      action={
        <Button variant="outline" className="h-11 md:h-9" onClick={onClear}>
          Limpar filtros
        </Button>
      }
    />
  );
}
