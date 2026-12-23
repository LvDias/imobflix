import { ExternalLink } from "lucide-react";
import type { DealLink } from "../api/use-privacy";

export function DealTabLink({ deal }: { deal: DealLink }) {
  return (
    <a href={`/negocios/${deal.id}`} target="_blank" rel="noopener" className="text-primary underline wrap-anywhere">
      {deal.property_title || "Negócio"}
      <ExternalLink className="ml-1 inline size-3.5" aria-hidden />
      <span className="sr-only"> (abre em nova aba)</span>
    </a>
  );
}
