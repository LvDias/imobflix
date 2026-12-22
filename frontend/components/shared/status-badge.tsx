import type { LucideIcon } from "lucide-react";
import { Badge } from "@/components/ui/badge";

const tones = {
  success: "text-success",
  warning: "text-warning",
  destructive: "text-destructive",
  muted: "text-muted-foreground",
};

export type Status = { label: string; icon: LucideIcon; tone: keyof typeof tones };

export function StatusBadge({ status: { label, icon: Icon, tone } }: { status: Status }) {
  return (
    <Badge variant="outline">
      <Icon className={tones[tone]} aria-hidden />
      {label}
    </Badge>
  );
}
