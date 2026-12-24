import { formatDateTime } from "@/components/shared/date-time";

export function Authorship({ changed_at, changed_by }: { changed_at: string; changed_by?: { name: string } | null }) {
  return (
    <p className="text-muted-foreground wrap-anywhere">
      {changed_by?.name ?? "Pessoa que saiu da conta"}, <time dateTime={changed_at}>{formatDateTime(changed_at)}</time>
    </p>
  );
}
