import { Card } from "@/components/ui/card";

export function DepartureSummary({ rows }: { rows: { label: string; value: React.ReactNode }[] }) {
  return (
    <Card className="py-4">
      <dl className="grid gap-4 px-4 text-sm md:grid-cols-3">
        {rows.map(({ label, value }) => (
          <div key={label} className="space-y-1">
            <dt className="text-muted-foreground">{label}</dt>
            <dd className="space-y-1 font-semibold tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
    </Card>
  );
}
