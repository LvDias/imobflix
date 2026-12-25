import { formatDateTime } from "@/components/shared/date-time";

type Props = {
  changed_at: string;
  changed_by?: { name: string } | null;
  // Nobody did it.
  isBySystem?: boolean;
};

export function Authorship({ changed_at, changed_by, isBySystem = false }: Props) {
  return (
    <p className="text-muted-foreground wrap-anywhere">
      {!isBySystem && `${changed_by?.name ?? "Autor não disponível"}, `}
      <time dateTime={changed_at}>{formatDateTime(changed_at)}</time>
    </p>
  );
}
