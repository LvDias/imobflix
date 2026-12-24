"use client";

import { useEffect, useRef, useState } from "react";
import { ChevronsUpDown, Plus } from "lucide-react";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { leavePage } from "@/lib/api/send";
import { cn } from "cn";
import { kindLabels, newAccounts, type AccountKind } from "./account-kind";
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
  creatable,
  side,
}: {
  accounts: Account[];
  activeId: string;
  creatable: AccountKind[];
  side: "left" | "bottom";
}) {
  const [open, setOpen] = useState(false);
  const [asking, setAsking] = useState(false);
  // It outlives the question, whose text would change while it closes.
  const [asked, setAsked] = useState<{ account: Account } | { path: string }>();
  const ask = (next: typeof asked) => {
    setAsked(next);
    setAsking(true);
  };
  const titleRef = useRef<HTMLHeadingElement>(null);
  const hasUnsavedText = useUnsavedText();
  const switching = useSwitchAccount();
  const active = accounts.find(({ id }) => id === activeId);

  if (!active) return null;
  const { name } = active;
  const kind = kindLabels[active.kind];
  const kindLine = <span className="block truncate text-xs">{kind}</span>;
  const single = accounts.length === 1;
  const [title, action] = single ? ["Suas contas", "Ver suas contas"] : ["Trocar de conta", "Trocar de conta"];
  // Open, it stays: the other account was lost while switching, and the list says so.
  if (single && !open && creatable.length === 0) {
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
        aria-label={`Conta ativa: ${name}, ${kind}. ${action}`}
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
        {...(single && { "aria-describedby": undefined })}
        onCloseAutoFocus={(event) => {
          if (!single || creatable.length > 0) return;
          event.preventDefault();
          document.getElementById("conteudo")?.focus();
        }}
      >
        <SheetHeader className="pr-14">
          <SheetTitle ref={titleRef} tabIndex={-1}>
            {title}
          </SheetTitle>
          {!single && (
            <SheetDescription>
              A troca vale para todas as abas abertas neste navegador. Nas outras, copie o que não foi
              salvo antes de recarregar.
            </SheetDescription>
          )}
        </SheetHeader>
        <div className="min-h-0 overflow-y-auto px-2 pt-1 pb-4">
          <AccountList
            accounts={accounts}
            activeId={activeId}
            switching={switching}
            onPick={(account) => {
              if (account.id === activeId) setOpen(false);
              else if (hasUnsavedText()) ask({ account });
              else void switching.open(account);
            }}
          />
          {creatable.length > 0 && (
            <div className="mt-2 space-y-1 border-t pt-2">
              {creatable.map((each) => (
                <button
                  key={each}
                  type="button"
                  aria-disabled={switching.pendingId !== undefined}
                  className="flex min-h-12 w-full items-center gap-3 rounded-md px-3 py-2 text-left text-base hover:bg-accent hover:text-accent-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring aria-disabled:opacity-50"
                  onClick={() => {
                    const { path } = newAccounts[each];
                    if (switching.pendingId) return;
                    if (hasUnsavedText()) ask({ path });
                    else leavePage(path);
                  }}
                >
                  <Plus className="size-5 shrink-0" aria-hidden />
                  {newAccounts[each].label}
                </button>
              ))}
            </div>
          )}
        </div>
        <LeaveDialog
          open={asking}
          onStay={() => setAsking(false)}
          onLeave={() => {
            if (asked && "path" in asked) leavePage(asked.path);
            else if (asked) void switching.open(asked.account);
            setAsking(false);
          }}
          fallbackFocus={titleRef}
          title="Descartar o que você digitou?"
          description={
            asked && "account" in asked
              ? `Ao trocar para ${asked.account.name}, o que não foi salvo se perde.`
              : "Ao sair desta página, o que não foi salvo se perde."
          }
          leaveLabel={asked && "account" in asked ? "Descartar e trocar" : "Descartar e sair"}
        />
      </SheetContent>
    </Sheet>
  );
}
