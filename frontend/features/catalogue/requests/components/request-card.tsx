import type { LucideIcon } from "lucide-react";
import { useId } from "react";
import { cn } from "cn";
import { Card } from "@/components/ui/card";
import { cardId } from "./next-card";

export function RequestCard({
  requestId,
  isWaiting,
  title,
  icon: Icon,
  iconClass,
  situation,
  actions,
  children,
}: {
  requestId: string;
  // For an answer of this account: the focus goes from one to the next.
  isWaiting: boolean;
  title: React.ReactNode;
  icon?: LucideIcon;
  iconClass?: string;
  situation: string;
  actions?: React.ReactNode;
  children: React.ReactNode;
}) {
  const id = useId();
  return (
    <li id={cardId(requestId)} data-waiting={isWaiting || undefined} tabIndex={-1} aria-labelledby={id} className="scroll-mt-24 rounded-xl">
      <Card className="gap-3 p-4 text-sm">
        <h4 id={id} className="text-base font-semibold wrap-anywhere">
          {title}
        </h4>
        <p className="flex items-start gap-1.5 font-medium">
          {Icon && <Icon className={cn("mt-0.5 size-4 shrink-0", iconClass)} aria-hidden />}
          <span className="min-w-0 wrap-anywhere">{situation}</span>
        </p>
        <div className="space-y-1 wrap-anywhere">{children}</div>
        {actions && <div className="flex flex-wrap gap-2">{actions}</div>}
      </Card>
    </li>
  );
}
