"use client";

import { useId, useRef } from "react";
import { Button } from "@/components/ui/button";
import { Sheet, SheetClose, SheetContent, SheetDescription, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { useMediaQuery } from "@/lib/use-media-query";
import { AgencyRuleText } from "./agency-rule-text";

// For sheets opened by several buttons: the focus goes back to the one used, or to the heading if it is gone.
export function useOpener(headingRef: React.RefObject<HTMLElement | null>) {
  const opener = useRef<HTMLElement>(null);
  return {
    remember: (event: React.MouseEvent<HTMLElement>) => {
      opener.current = event.currentTarget;
    },
    onCloseAutoFocus: (event: Event) => {
      event.preventDefault();
      (opener.current?.isConnected ? opener.current : headingRef.current)?.focus();
    },
  };
}

export function RuleSheet({
  title,
  description,
  version,
  holdDays,
  open,
  onOpenChange,
  onCloseAutoFocus,
}: {
  title: string;
  description: string;
  version: number;
  holdDays: number;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const wide = useMediaQuery("(min-width: 768px)");
  const titleId = useId();
  const titleRef = useRef<HTMLHeadingElement>(null);
  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent
        side={wide ? "right" : "bottom"}
        className="max-h-dvh gap-0 pb-[env(safe-area-inset-bottom)] md:w-full md:max-w-[30rem]"
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          titleRef.current?.focus();
        }}
        onCloseAutoFocus={onCloseAutoFocus}
      >
        <SheetHeader className="pr-14">
          <SheetTitle ref={titleRef} tabIndex={-1} className="wrap-anywhere">
            <span id={titleId}>{title}</span>
          </SheetTitle>
          <SheetDescription>{description}</SheetDescription>
        </SheetHeader>
        <div
          role="region"
          aria-labelledby={titleId}
          tabIndex={0}
          className="min-h-0 overflow-y-auto px-4 pt-1 pb-6 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
        >
          <AgencyRuleText version={version} holdDays={holdDays} heading="h3" />
        </div>
        <div className="border-t p-4">
          <SheetClose asChild>
            <Button variant="outline" className="h-11 w-full">
              Fechar
            </Button>
          </SheetClose>
        </div>
      </SheetContent>
    </Sheet>
  );
}
