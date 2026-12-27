import { useQuery } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { answer } from "@/features/customers/shared/api/answer";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { api } from "@/lib/api/client";
import type { Deal } from "../api/use-closing";

// It warns and does not block: closing records what already happened. A reading that fails says nothing.
export function UnitNotice({ deal: { id, linked_development: linked } }: { deal: Deal }) {
  const { canReadUnits } = usePropertyAccess();
  const unit_id = linked?.unit_id;
  const { data: unit } = useQuery({
    queryKey: ["properties", "developments", "units", "to-close", unit_id],
    queryFn: ({ signal }) =>
      answer(
        api.GET("/api/developments/{id}/units/{unit_id}", {
          params: { path: { id: String(linked?.id), unit_id: String(unit_id) } },
          signal,
        }),
      ),
    enabled: canReadUnits && Boolean(unit_id) && !linked?.is_removed,
    refetchOnMount: "always",
  });
  const isTaken = unit?.situation === "reserved" && unit.reservation?.deal_id !== id;
  return (
    <div role="status" className="empty:sr-only">
      {isTaken && (
        <Alert role="presentation">
          <TriangleAlert className="text-warning!" aria-hidden />
          <AlertDescription className="text-foreground">Esta unidade está reservada para outro negócio.</AlertDescription>
        </Alert>
      )}
    </div>
  );
}
