"use client";

import { useEffect, useRef, useState } from "react";
import { ChevronsUpDown } from "lucide-react";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { cn } from "cn";
import { kindLabels } from "./account-kind";
import { AccountList, useSwitchAccount, type Account } from "./account-list";
import { LeaveDialog } from "./leave-dialog";

function useUnsavedText() {
  const typed = useRef(new Map<HTMLInputElement | HTMLTextAreaElement, string>());
  useEffect(() => {
    const before = new WeakMap<EventTarget, string>();
    const fieldOf = ({ target }: Event) => {
      const isField = target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
      return isField && target.type !== "search" && target.closest("main form") ? target : undefined;
    };
    const enter = (event: Event) => {
      const field = fieldOf(event);
      if (field && !before.has(field)) before.set(field, field.value);
    };
    // The first typing knows better: a field focused as it opens may still be empty in the focus event.
    const start = (event: Event) => {
      const field = fieldOf(event);
      if (field && !typed.current.has(field)) before.set(field, field.value);
    };
    const type = (event: Event) => {
      const field = fieldOf(event);
      if (field) typed.current.set(field, before.get(field) ?? "");
    };
    document.addEventListener("focusin", enter);
    document.addEventListener("beforeinput", start);
    document.addEventListener("input", type);
    return () => {
      document.removeEventListener("focusin", enter);
      document.removeEventListener("beforeinput", start);
      document.removeEventListener("input", type);
    };
  }, []);
  // Asks the pages that already hold the browser from closing, and then any form that was typed in and is still open.
  return () =>
    !window.dispatchEvent(new Event("beforeunload", { cancelable: true })) ||
    [...typed.current].some(([field, before]) => field.isConnected && field.value !== before);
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
  const active = accounts.find(({ id }) => id === activeId);

  if (!active) return null;
  const { name } = active;
  const kind = kindLabels[active.kind];
  const kindLine = <span className="block truncate text-xs">{kind}</span>;
  const single = accounts.length === 1;
  // Open, it stays: the other account was lost while switching, and the list says so.
  if (single && !open) {
    return (
      <p className="min-w-0 text-sm">
        <span className={cn("block", side === "left" ? "wrap-anywhere" : "truncate")}>
          <span className="sr-only">Conta ativa: </span>
          {name}
        </span>{" "}
        {kindLine}
      </p>
    );
  }
  return (
    <Sheet open={open} onOpenChange={(next) => (next || !(switching.pendingId || asking)) && setOpen(next)}>
      <SheetTrigger
        aria-label={`Conta ativa: ${name}, ${kind}. Trocar de conta`}
        className={cn(
          "flex min-w-0 items-center gap-2 rounded-md text-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring",
          side === "left"
            ? "min-h-9 w-full justify-between px-3 py-1.5 hover:bg-sidebar-accent hover:text-sidebar-accent-foreground"
            : "h-11 px-2",
        )}
      >
        <span className="min-w-0 text-left">
          <span className={side === "left" ? "line-clamp-2 wrap-anywhere" : "block truncate"}>{name}</span>{" "}
          {kindLine}
        </span>
        <ChevronsUpDown className="size-4 shrink-0" aria-hidden />
      </SheetTrigger>
      <SheetContent side={side} className="max-h-dvh gap-0 pb-[env(safe-area-inset-bottom)]"
        onCloseAutoFocus={(event) => {
          if (!single) return;
          event.preventDefault();
          document.getElementById("conteudo")?.focus();
        }}
      >
        <SheetHeader className="pr-14">
          <SheetTitle ref={titleRef} tabIndex={-1}>
            Trocar de conta
          </SheetTitle>
          <SheetDescription>
            A troca vale para todas as abas abertas neste navegador. Nas outras, copie o que não foi
            salvo antes de recarregar.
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
