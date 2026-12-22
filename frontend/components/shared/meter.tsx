import { cn } from "cn";

const fills = { primary: "bg-primary", warning: "bg-warning", destructive: "bg-destructive" };

export function Meter({ value, max, tone = "primary" }: { value: number; max: number; tone?: keyof typeof fills }) {
  const share = max > 0 ? Math.min(Math.max(value / max, 0), 1) : 0;
  return (
    <div aria-hidden className="h-2 overflow-hidden rounded-full border border-input bg-muted">
      <div className={cn("h-full", fills[tone])} style={{ width: `${share * 100}%` }} />
    </div>
  );
}
