type Part = "total" | "settled";
export type MonthRow<Name extends string = string> = { month: number } & Record<Name, Record<Part, number>>;

export function MonthlyChart({ title }: { title: string } & Record<string, unknown>) {
  return <h2>{title}</h2>;
}
