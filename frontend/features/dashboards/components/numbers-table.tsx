import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { Numbers } from "../api/use-dashboard";
import type { Unit } from "../texts";
import { Amount } from "./amount";

export function NumbersTable({
  title,
  head,
  rows,
  columns,
  unit,
}: {
  title: string;
  // Of the first column: "Mês", "Categoria".
  head: string;
  rows: NonNullable<Numbers["rows"]>;
  columns: Numbers["columns"];
  unit: Unit;
}) {
  return (
    <Table>
      <caption className="sr-only">{title}</caption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">{head}</TableHead>
          {columns.map(({ label }) => (
            <TableHead key={label} scope="col" className="text-right">
              {label}
            </TableHead>
          ))}
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map(({ key, label, values }) => (
          <TableRow key={key}>
            <TableHead scope="row" className="font-normal whitespace-normal wrap-anywhere">
              {label}
            </TableHead>
            {columns.map((column, index) => (
              <TableCell key={column.label} className="text-right whitespace-normal">
                <Amount value={values[index]} unit={unit} />
              </TableCell>
            ))}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}
