"use client";

import { useId } from "react";
import { cn } from "cn";
import { Money } from "@/components/shared/money-text";
import { RadioField } from "@/components/shared/radio-field";
import { StatusBadge } from "@/components/shared/status-badge";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import type { Category } from "../../shared/api/use-catalog";
import { CategoryChoices } from "../../shared/components/choices";
import type { StatementLine } from "../api/imports";
import {
  answerOf,
  dateText,
  detailOf,
  groupsOf,
  isCommission,
  nameOf,
  settlesText,
  statusOf,
  type Answer,
  type Commission,
  type ImportRow,
} from "../lines";
import { OtherAmount, type AwaitedList } from "./other-amount";

type Props = {
  rows: ImportRow[];
  account: string;
  // Only in a book that has commissions.
  awaited?: AwaitedList;
  categories: Category[];
  pointsMissing: boolean;
  onTick: (row: ImportRow, ticked: boolean) => void;
  onAnswer: (row: ImportRow, answer: Answer) => void;
  onOther: (row: ImportRow, commission?: Commission) => void;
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

const answersOf = (line: StatementLine): { value: Answer; label: string }[] => [
  { value: "out", label: "Deixar de fora" },
  { value: "settle", label: isCommission(line) ? "É esta comissão" : "É este lançamento" },
  { value: "import", label: "É outro dinheiro" },
];

function AnswerField({ row, account, onAnswer }: Pick<LineProps, "row" | "account" | "onAnswer">) {
  return (
    <div className="space-y-1">
      <RadioField
        legend={`O que fazer com ${nameOf(row.line)}`}
        hidesLegend
        help={detailOf(row.line)}
        className="gap-0"
        value={answerOf(row)}
        onValueChange={(answer) => onAnswer(row, answer as Answer)}
        options={answersOf(row.line)}
      />
      <p role="status" className="text-sm wrap-anywhere tabular-nums empty:sr-only">
        {row.settles && settlesText(row.line, account)}
      </p>
    </div>
  );
}

function CategorySelect({ row, categories, pointsMissing, onCategory }: Pick<LineProps, "row" | "categories" | "pointsMissing" | "onCategory">) {
  const { line, selectable, asks, ticked, settles, category } = row;
  if (!selectable || !line.direction || settles || (asks && !ticked)) return null;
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

// What the line asks, and what it says of a commission.
function Commissions({ row, awaited, onOther, ...props }: Pick<LineProps, "row" | "awaited" | "onOther" | "account" | "onAnswer">) {
  return (
    <>
      {row.asks && !row.other && <AnswerField row={row} {...props} />}
      {awaited && row.selectable && row.line.direction === "in" && (
        <OtherAmount {...awaited} row={row} onChoose={(commission) => onOther(row, commission)} />
      )}
    </>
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

// The label of the checkbox, where the line has one.
function LineText({ row, id, className, children }: { row: ImportRow; id: string; className?: string; children: React.ReactNode }) {
  const classes = cn(className, textClass(row));
  if (row.asks) return <div className={cn("flex text-sm", classes)}>{children}</div>;
  return (
    <Label htmlFor={id} className={classes}>
      {children}
    </Label>
  );
}

function LineBlock({ row, id, ...props }: LineProps) {
  const { line } = row;
  return (
    <li className="space-y-2 px-4 py-3">
      <div className="flex gap-3">
        {!row.asks && (
          <div className="pt-1">
            <LineCheckbox row={row} id={id} onTick={props.onTick} />
          </div>
        )}
        <LineText row={row} id={id} className="min-h-11 min-w-0 flex-1 flex-col items-stretch gap-1">
          <span className="line-clamp-3 text-base leading-snug wrap-anywhere large-text:line-clamp-none">{line.description}</span>
          <span className="flex flex-wrap justify-between gap-x-3 gap-y-1 tabular-nums">
            <span className="text-muted-foreground">{dateText(line)}</span>
            <Amount line={line} />
          </span>
        </LineText>
      </div>
      <div className="space-y-1">
        <StatusBadge status={statusOf(line)} />
        {!row.asks && <Detail line={line} id={id} />}
      </div>
      <Commissions row={row} {...props} />
      <CategorySelect row={row} {...props} />
    </li>
  );
}

function LineRow({ row, id, ...props }: LineProps) {
  const { line } = row;
  return (
    <TableRow>
      <TableCell className="pl-4">
        {!row.asks && <LineCheckbox row={row} id={id} onTick={props.onTick} />}
      </TableCell>
      <TableCell className={cn("tabular-nums", mutedClass(row))}>{dateText(line)}</TableCell>
      <TableCell className="min-w-36 space-y-1 whitespace-normal">
        <LineText row={row} id={id}>
          <span className="line-clamp-3 leading-snug wrap-anywhere">{line.description}</span>
        </LineText>
        <div className="xl:hidden">
          <StatusBadge status={statusOf(line)} />
        </div>
        {!row.asks && <Detail line={line} id={id} />}
        <Commissions row={row} {...props} />
      </TableCell>
      <TableCell className="max-xl:hidden">
        <StatusBadge status={statusOf(line)} />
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
