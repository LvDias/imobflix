import { audienceText, statusOf, type DeskRow } from "@/components/shared/listing-copy/holds";
import { Money } from "@/components/shared/money-text";
import { StatusBadge } from "@/components/shared/status-badge";

function Cover({ row: { cover } }: { row: DeskRow }) {
  const [smallest] = cover;
  if (!smallest) return null;
  // The browser asks the storage directly: the image cache of Next would keep a copy.
  // eslint-disable-next-line @next/next/no-img-element
  return <img src={smallest.url} alt="" loading="lazy" className="h-15 w-20 shrink-0 rounded-md object-cover" />;
}

export function OfferSummary({ row, children }: { row: DeskRow; children?: React.ReactNode }) {
  const { audience, code, price_cents, title } = row;
  return (
    <div className="flex items-start gap-3">
      <Cover row={row} />
      <div className="min-w-0 flex-1 space-y-1">
        <p className="font-semibold wrap-anywhere">{title}</p>
        <p className="text-muted-foreground tabular-nums">{code}</p>
        {typeof price_cents === "number" && (
          <p>
            <Money cents={price_cents} />
          </p>
        )}
        {audience && <StatusBadge status={statusOf(row)} />}
        {audience && <p>{audienceText(row)}</p>}
        {children}
      </div>
    </div>
  );
}
