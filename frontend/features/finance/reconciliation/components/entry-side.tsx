import { cn } from "cn";
import { entryGroups } from "../../shared/amounts";
import type { Entry } from "../../shared/api/entry-invoice";
import { EntryAmount } from "../../shared/components/entry-amount";
import { shownDate } from "../../shared/periods";
import { rowHeadingId } from "./row-focus";

export function EntrySide({
  label,
  labelAlways = false,
  entry,
  isRow = false,
}: {
  label: string;
  labelAlways?: boolean;
  entry: Entry;
  isRow?: boolean;
}) {
  const { icon: Icon, label: group } = entryGroups[entry.group];
  const name = "text-base font-semibold wrap-anywhere";
  return (
    <div className="min-w-0 space-y-1">
      <p className={cn("text-sm wrap-anywhere text-muted-foreground", !labelAlways && "lg:sr-only")}>{label}</p>
      {isRow ? (
        <h3 id={rowHeadingId(entry.id)} tabIndex={-1} className={name}>
          {entry.description}
        </h3>
      ) : (
        <p className={name}>{entry.description}</p>
      )}
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1">
        <p className="flex items-center gap-1.5 text-sm text-muted-foreground tabular-nums">
          {shownDate(entry.date)} · <Icon className="size-4 shrink-0" aria-hidden />
          {group}
        </p>
        <span className="text-base font-semibold">
          <EntryAmount entry={entry} />
        </span>
      </div>
    </div>
  );
}
