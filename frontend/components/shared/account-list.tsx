"use client";

import { useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Check, ChevronRight } from "lucide-react";
import { Card } from "@/components/ui/card";
import { ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { currentUserKey, switchAccount } from "@/lib/session";
import { cn } from "cn";
import { accountSummary } from "./account-kind";
import { focusOnMount, maybeDone } from "./failure-text";
import { isUnconfirmed } from "./form-sheet";
import { FormAlert } from "./form-alert";
import { accountNotOpened, accountNotSwitched } from "./messages";

export type Account = components["schemas"]["OwnWorkspaceDto"];

export function useSwitchAccount() {
  const queryClient = useQueryClient();
  const busy = useRef(false);
  const [pendingId, setPendingId] = useState<string>();
  const [failure, setFailure] = useState<{ text: string }>();
  return {
    pendingId,
    failure,
    async open({ id }: Pick<Account, "id">, path?: string) {
      if (busy.current) return;
      busy.current = true;
      setPendingId(id);
      setFailure(undefined);
      try {
        await switchAccount(id, path);
      } catch (error) {
        const gone = error instanceof ApiError && error.status === 404;
        if (gone) void queryClient.invalidateQueries({ queryKey: currentUserKey });
        // The account of the session may have changed: trying again opens the chosen one either way.
        const isLost = error instanceof Error && isUnconfirmed(error);
        const notSwitched = isLost ? maybeDone(error, "a conta foi trocada", "tente de novo") : accountNotSwitched;
        setFailure({ text: gone ? accountNotOpened : notSwitched });
        setPendingId(undefined);
        busy.current = false;
      }
    },
  };
}

export function AccountList({
  accounts,
  activeId,
  switching: { pendingId, failure },
  onPick,
}: {
  accounts: Account[];
  activeId?: string;
  switching: Pick<ReturnType<typeof useSwitchAccount>, "pendingId" | "failure">;
  onPick: (account: Account) => void;
}) {
  const choosing = activeId === undefined;
  const List = choosing ? Card : "div";
  return (
    <div className="space-y-4">
      {failure && (
        <div key={pendingId} ref={focusOnMount} tabIndex={-1}>
          <FormAlert>{failure.text}</FormAlert>
        </div>
      )}
      <List className={cn(choosing && "gap-0 overflow-hidden py-0")}>
        <ul aria-label="Suas contas" className={choosing ? "divide-y" : "space-y-1"}>
          {accounts.map((account) => {
            const active = account.id === activeId;
            return (
              <li key={account.id}>
                <button
                  type="button"
                  aria-current={active || undefined}
                  aria-disabled={pendingId !== undefined}
                  className={cn(
                    "flex min-h-12 w-full items-center gap-3 py-2 text-left text-base hover:bg-accent hover:text-accent-foreground focus-visible:outline-2 focus-visible:outline-ring aria-disabled:opacity-50 aria-[current]:bg-accent aria-[current]:font-semibold aria-[current]:text-accent-foreground",
                    choosing ? "px-4 focus-visible:-outline-offset-2" : "rounded-md px-3 focus-visible:outline-offset-2",
                  )}
                  onClick={() => pendingId === undefined && onPick(account)}
                >
                  <span className="min-w-0 flex-1 wrap-anywhere">
                    {account.name}{" "}
                    <span className="block text-sm font-normal text-muted-foreground">{accountSummary(account)}</span>
                  </span>
                  {pendingId === account.id && <span className="shrink-0 text-sm">Trocando…</span>}
                  {choosing && pendingId !== account.id && (
                    <ChevronRight className="size-5 shrink-0 text-muted-foreground" aria-hidden />
                  )}
                  {active && (
                    <span className="flex shrink-0 items-center gap-1 text-sm">
                      <Check className="size-4" aria-hidden />
                      Conta atual
                    </span>
                  )}
                </button>
              </li>
            );
          })}
        </ul>
      </List>
    </div>
  );
}
