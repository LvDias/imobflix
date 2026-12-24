import { Lock } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { formatDay } from "./dates";

export function HeldBadge({ until }: { until: string | null | undefined }) {
  if (!until) return null;
  return (
    <Badge variant="outline">
      <Lock aria-hidden />
      <span>
        Retido até <time dateTime={until}>{formatDay(until)}</time>
      </span>
    </Badge>
  );
}

export function HoldNotice({ until, children }: { until: string; children: React.ReactNode }) {
  return (
    <Alert role="note">
      <Lock aria-hidden />
      <AlertDescription className="block text-foreground wrap-anywhere">
        <strong className="font-semibold">
          Retido até o fim do dia <time dateTime={until}>{formatDay(until)}</time>.
        </strong>{" "}
        {children}
      </AlertDescription>
    </Alert>
  );
}
