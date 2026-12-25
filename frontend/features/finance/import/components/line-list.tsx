"use client";

import { useId } from "react";
import { cn } from "cn";
import { Money } from "@/components/shared/money-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import type { Category } from "../../shared/api/use-catalog";
import { CategoryChoices } from "../../shared/components/choices";
import type { StatementLine } from "../api/imports";
import { dateText, detailOf, groupsOf, lineStatuses, nameOf, type ImportRow } from "../lines";

type Props = {
  rows: ImportRow[];
  categories: Category[];
  pointsMissing: boolean;
  onTick: (row: ImportRow, ticked: boolean) => void;
  onCategory: (row: ImportRow, category: string) => void;
};

export function LineList({ caption, ...props }: Props & { caption: string }) {
  const id = useId();
  const wide = useMediaQuery("(min-width: 768px)");
  if (!wide) {
    return (
      <ul className="divide-y rounded-xl border bg-card">
        {props.rows.map((row) => (
          <LineBlock key={row.line.number} {...props} row={row} id={`${id}-${row.line.number}`} />
        ))}
      </ul>
    );
  }
  return (
    <div className="rounded-xl border bg-card">
      <Table>
        <TableCaption className="sr-only">{caption}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead className="pl-4">
              <span className="sr-only">Importar</span>
            </TableHead>
            <TableHead>Data</TableHead>
            <TableHead>Descrição</TableHead>
            <TableHead className="max-xl:hidden">Situação</TableHead>
            <TableHead>Categoria</TableHead>
            <TableHead className="pr-4 text-right">Valor</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {props.rows.map((row) => (
            <LineRow key={row.line.number} {...props} row={row} id={`${id}-${row.line.number}`} />
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

type LineProps = Omit<Props, "rows"> & { row: ImportRow; id: string };

const detailId = (id: string) => `${id}-detail`;

function LineCheckbox({ row, id, onTick }: Pick<LineProps, "row" | "id" | "onTick">) {
  return (
    <Checkbox
      id={id}
      aria-label={nameOf(row.line)}
      aria-describedby={detailOf(row.line) ? detailId(id) : undefined}
      checked={row.ticked}
      disabled={!row.selectable}
      onCheckedChange={(checked) => onTick(row, checked === true)}
    />
  );
}

function CategorySelect({ row, categories, pointsMissing, onCategory }: Omit<LineProps, "id" | "onTick">) {
  const { line, selectable, ticked, category } = row;
  if (!selectable || !line.direction) return null;
  return (
    <NativeSelect
      aria-label={`Categoria de ${line.description}, ${dateText(line)}`}
      aria-invalid={pointsMissing && ticked && !category}
      value={category}
      onChange={(event) => onCategory(row, event.target.value)}
    >
      <NativeSelectOption value="">Escolha a categoria</NativeSelectOption>
      <CategoryChoices categories={categories} groups={groupsOf[line.direction]} />
    </NativeSelect>
  );
}

function Amount({ line: { amount, direction } }: { line: StatementLine }) {
  if (!amount || !direction) return <span className="text-sm text-muted-foreground">Valor não lido</span>;
  return <Money cents={amount} sign={direction === "in" ? "+" : "−"} />;
}

function Detail({ line, id }: { line: StatementLine; id: string }) {
  const detail = detailOf(line);
  return (
    detail && (
      <p id={detailId(id)} className="text-xs wrap-anywhere text-muted-foreground tabular-nums">
        {detail}
      </p>
    )
  );
}

const mutedClass = ({ selectable }: ImportRow) => !selectable && "text-muted-foreground";
const textClass = (row: ImportRow) => cn("font-normal", !row.selectable && "cursor-default", mutedClass(row));

function LineBlock({ row, id, ...props }: LineProps) {
  const { line } = row;
  return (
    <li className="space-y-2 px-4 py-3">
      <div className="flex gap-3">
        <div className="pt-1">
          <LineCheckbox row={row} id={id} onTick={props.onTick} />
        </div>
        <Label htmlFor={id} className={cn("min-h-11 min-w-0 flex-1 flex-col items-stretch gap-1", textClass(row))}>
          <span className="line-clamp-3 text-base leading-snug wrap-anywhere large-text:line-clamp-none">{line.description}</span>
          <span className="flex flex-wrap justify-between gap-x-3 gap-y-1 tabular-nums">
            <span className="text-muted-foreground">{dateText(line)}</span>
            <Amount line={line} />
          </span>
        </Label>
      </div>
      <div className="space-y-1">
        <StatusBadge status={lineStatuses[line.situation]} />
        <Detail line={line} id={id} />
      </div>
      <CategorySelect row={row} {...props} />
    </li>
  );
}

function LineRow({ row, id, ...props }: LineProps) {
  const { line } = row;
  return (
    <TableRow>
      <TableCell className="pl-4">
        <LineCheckbox row={row} id={id} onTick={props.onTick} />
      </TableCell>
      <TableCell className={cn("tabular-nums", mutedClass(row))}>{dateText(line)}</TableCell>
      <TableCell className="min-w-36 space-y-1 whitespace-normal">
        <Label htmlFor={id} className={textClass(row)}>
          <span className="line-clamp-3 leading-snug wrap-anywhere">{line.description}</span>
        </Label>
        <div className="xl:hidden">
          <StatusBadge status={lineStatuses[line.situation]} />
        </div>
        <Detail line={line} id={id} />
      </TableCell>
      <TableCell className="max-xl:hidden">
        <StatusBadge status={lineStatuses[line.situation]} />
      </TableCell>
      <TableCell className="w-48 min-w-40 xl:w-60">
        <CategorySelect row={row} {...props} />
      </TableCell>
      <TableCell className={cn("pr-4 text-right", mutedClass(row))}>
        <Amount line={line} />
      </TableCell>
    </TableRow>
  );
}
