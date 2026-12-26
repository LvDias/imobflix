"use client";

import { cn } from "cn";
import { ArrowRightLeft, GripVertical } from "lucide-react";
import Link from "next/link";
import { useLayoutEffect, useRef } from "react";
import { focusNext } from "@/components/shared/focus-next";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import type { DealCard as Deal } from "../api/use-deals";
import { DealDetails, highlightBorder, Highlights } from "./deal-details";
import { stageHeadingId } from "./focus-deal";

export function MoveButton({ deal, onMove }: { deal: Deal; onMove: (deal: Deal) => void }) {
  return (
    <Button
      variant="outline"
      data-control="mover"
      className="relative h-11 md:h-9"
      aria-label={`Mover negócio de ${deal.customer.name}`}
      onClick={() => onMove(deal)}
    >
      <ArrowRightLeft aria-hidden />
      Mover
    </Button>
  );
}

export function CardPreview({ deal, ...details }: { deal: Deal; ended: boolean; hidesAssignees: boolean }) {
  return (
    <Card className={cn("gap-2 p-3 shadow-lg motion-safe:rotate-2", highlightBorder(deal))}>
      <Highlights deal={deal} />
      <p className="line-clamp-2 font-semibold wrap-anywhere">{deal.customer.name}</p>
      <DealDetails deal={deal} {...details} />
    </Card>
  );
}

export function DealCard({
  deal,
  ended,
  hidesAssignees,
  badge,
  handle,
  held = false,
  onMove,
  ...item
}: Omit<React.ComponentProps<"li">, "children"> & {
  deal: Deal;
  ended: boolean;
  hidesAssignees: boolean;
  badge?: React.ReactNode;
  handle?: React.ComponentProps<"button">;
  held?: boolean;
  onMove: (deal: Deal) => void;
}) {
  const ref = useRef<HTMLLIElement>(null);
  const { id, stage_id, customer } = deal;

  useLayoutEffect(() => {
    const card = ref.current;
    return () => {
      if (!card?.contains(document.activeElement)) return;
      setTimeout(() => {
        if (!card.isConnected) focusNext(null, document.getElementById(stageHeadingId(stage_id)));
      });
    };
  }, [stage_id]);

  return (
    <li ref={ref} tabIndex={-1} data-deal={id} className="scroll-m-2 rounded-xl" {...item}>
      <Card className={cn("relative gap-2 p-3", handle && "md:select-none", highlightBorder(deal), held && "outline-2 outline-dashed outline-primary")}>
        <Highlights deal={deal} />
        <Link
          href={`/negocios/${id}`}
          draggable={false}
          className="font-semibold text-primary underline [-webkit-touch-callout:none] after:absolute after:inset-0 after:rounded-xl"
        >
          <span className="line-clamp-2 wrap-anywhere">{customer.name}</span>
        </Link>
        {badge}
        <DealDetails
          deal={deal}
          ended={ended}
          hidesAssignees={hidesAssignees}
          actions={
            <div className="ml-auto flex gap-2">
              {handle && (
                <Button
                  variant="outline"
                  size="icon"
                  data-control="handle"
                  className="relative hidden cursor-grab md:inline-flex"
                  aria-label={`Arrastar negócio de ${customer.name}`}
                  {...handle}
                >
                  <GripVertical aria-hidden />
                </Button>
              )}
              <MoveButton deal={deal} onMove={onMove} />
            </div>
          }
        />
      </Card>
    </li>
  );
}
