import { Building2, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { StatusBadge, type Status } from "@/components/shared/status-badge";
import { Card } from "@/components/ui/card";
import { formatPlace } from "../../shared/format";
import type { DevelopmentSummary } from "../api/use-developments";
import { lowestPriceText, rangesText, worksText } from "../format";

export const expiredList: Status = { label: "Tabela vencida", icon: TriangleAlert, tone: "warning" };

export function DevelopmentCards({ developments }: { developments: DevelopmentSummary[] }) {
  return (
    <ul className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
      {developments.map((development) => {
        const works = worksText(development);
        const ranges = rangesText(development);
        return (
          <li key={development.id} className="min-w-0">
            <Card className="relative h-full gap-2 overflow-hidden p-0 pb-4">
              <Cover development={development} />
              <div className="space-y-1 px-4 text-sm">
                <Link
                  href={`/imoveis/empreendimentos/${development.id}`}
                  className="text-base font-semibold text-primary underline after:absolute after:inset-0 after:rounded-xl"
                >
                  <span className="line-clamp-2 wrap-anywhere">{development.name}</span>
                </Link>
                <p className="line-clamp-2 text-muted-foreground wrap-anywhere">{development.developer_name}</p>
                <p className="line-clamp-2 wrap-anywhere">{formatPlace(development)}</p>
                {works && <p className="tabular-nums">{works}</p>}
                {ranges && <p className="tabular-nums">{ranges}</p>}
                <p className="text-base font-semibold tabular-nums">{lowestPriceText(development)}</p>
                {development.price_list_state === "expired" && <StatusBadge status={expiredList} />}
              </div>
            </Card>
          </li>
        );
      })}
    </ul>
  );
}

// The name under it already says which development it is.
function Cover({ development: { cover } }: { development: DevelopmentSummary }) {
  const versions = cover?.versions ?? [];
  const image = versions.find(({ width }) => width >= 640) ?? versions.at(-1);
  if (!image) {
    return (
      <div className="flex aspect-video items-center justify-center bg-muted">
        <Building2 className="size-8 text-muted-foreground" aria-hidden />
      </div>
    );
  }
  // The browser asks the storage directly: the image cache of Next would keep a copy.
  // eslint-disable-next-line @next/next/no-img-element
  return <img src={image.url} alt="" loading="lazy" className="aspect-video w-full object-cover" />;
}
