"use client";

import { useEffect, useRef, useState } from "react";
import { ChevronsUpDown } from "lucide-react";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { cn } from "cn";
import { AccountList, useSwitchAccount, type Account } from "./account-list";
import { LeaveDialog } from "./leave-dialog";

function useUnsavedText() {
  const typed = useRef(new Set<HTMLInputElement | HTMLTextAreaElement>());
  useEffect(() => {
    const remember = ({ target }: Event) => {
      const isField = target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
      if (isField && target.closest("main form")) typed.current.add(target);
    };
    document.addEventListener("input", remember);
    return () => document.removeEventListener("input", remember);
  }, []);
  // Asks the pages that already hold the browser from closing, and then any form that was typed in and is still open.
  return () =>
    !window.dispatchEvent(new Event("beforeunload", { cancelable: true })) ||
    [...typed.current].some((field) => field.isConnected && field.value !== "");
}

export function AccountSwitcher({
  accounts,
  activeId,
  side,
}: {
  accounts: Account[];
  activeId: string;
  side: "left" | "bottom";
}) {
  const [open, setOpen] = useState(false);
  const [asking, setAsking] = useState<Account>();
  const titleRef = useRef<HTMLHeadingElement>(null);
  const hasUnsavedText = useUnsavedText();
  const switching = useSwitchAccount();
  const name = accounts.find(({ id }) => id === activeId)?.name;
  const nameClass = cn("min-w-0 text-left", side === "left" ? "line-clamp-2 wrap-anywhere" : "truncate");

  if (!name) return null;
  if (accounts.length === 1) {
    return (
      <p className={cn("min-w-0 text-sm", side === "left" ? "wrap-anywhere" : "truncate")}>
        <span className="sr-only">Conta ativa: </span>
        {name}
      </p>
    );
  }
  return (
    <Sheet open={open} onOpenChange={(next) => (next || !switching.pendingId) && setOpen(next)}>
      <SheetTrigger
        aria-label={`Conta ativa: ${name}. Trocar de conta`}
        className={cn(
          "flex min-w-0 items-center gap-2 rounded-md text-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
          side === "left"
            ? "min-h-9 w-full justify-between px-3 py-1.5 hover:bg-sidebar-accent hover:text-sidebar-accent-foreground"
            : "h-11 px-2",
        )}
      >
        <span className={nameClass}>{name}</span>
        <ChevronsUpDown className="size-4 shrink-0" aria-hidden />
      </SheetTrigger>
      <SheetContent side={side} className="max-h-dvh gap-0 pb-[env(safe-area-inset-bottom)]">
        <SheetHeader className="pr-14">
          <SheetTitle ref={titleRef} tabIndex={-1}>
            Trocar de conta
          </SheetTitle>
          <SheetDescription>
            A troca vale para todas as abas abertas neste navegador. O que não foi salvo nelas se perde.
          </SheetDescription>
        </SheetHeader>
        <div className="min-h-0 overflow-y-auto px-2 pt-1 pb-4">
          <AccountList
            accounts={accounts}
            activeId={activeId}
            switching={switching}
            onPick={(account) => {
              if (account.id === activeId) setOpen(false);
              else if (hasUnsavedText()) setAsking(account);
              else void switching.open(account);
            }}
          />
        </div>
        <LeaveDialog
          open={asking !== undefined}
          onStay={() => setAsking(undefined)}
          onLeave={() => {
            if (asking) void switching.open(asking);
            setAsking(undefined);
          }}
          fallbackFocus={titleRef}
          title="Descartar o que você digitou?"
          description={`Ao trocar para ${asking?.name}, o que não foi salvo se perde.`}
          leaveLabel="Descartar e trocar"
        />
      </SheetContent>
    </Sheet>
  );
}
