"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState } from "react";
import { FormProvider, useForm } from "react-hook-form";
import { toast } from "sonner";
import { maybeDone } from "@/components/shared/failure-text";
import { isFocusAround } from "@/components/shared/focus-next";
import { FormSheet, FormSheetFooter, isUnconfirmed, useLateFailure } from "@/components/shared/form-sheet";
import { SaveFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { ApiError } from "@/lib/api/client";
import { useMemberDepartureWrites, type SettledDeal } from "../api/use-record";
import { commissionSchema, noCommission, toCommissionBody } from "../schemas/settlement";
import { CommissionFields } from "./commission-fields";
import { commissionState } from "./record-texts";

const recorded = "a comissão foi registrada";

type Props = { departureId: string; deal: SettledDeal; who: string; onDone: () => void };

export function CommissionSheet({ sheet, ...props }: Props & { sheet: SheetControl["sheet"] }) {
  const { deal } = props;
  // The deal of this sheet got its first commission from another person meanwhile.
  const [gotOne, setGotOne] = useState<SettledDeal>();
  const isChange = Boolean(deal.commission) || gotOne === deal;
  return (
    <FormSheet title={isChange ? "Alterar comissão" : "Registrar comissão"} startsAtTitle {...sheet}>
      <CommissionForm {...props} onGotOne={() => setGotOne(deal)} />
    </FormSheet>
  );
}

function CommissionForm({ departureId, deal, who, onDone, onGotOne }: Props & { onGotOne: () => void }) {
  const { recordCommission, reload, rereadCommission } = useMemberDepartureWrites(departureId);
  const id = useId();
  const isLate = useLateFailure(`Não deu para confirmar se ${recorded}. Confira o negócio antes de repetir.`);
  // The one on the screen: only it is replaced. Another one is shown first, and then takes its place.
  const [shown, setShown] = useState(deal.commission);
  const [failure, setFailure] = useState<Error>();
  const [news, setNews] = useState<{ turn: number; is?: "unread" | "reading" | "changed" }>({ turn: 0 });
  const form = useForm({ resolver: zodResolver(commissionSchema), defaultValues: noCommission });
  const { isDirty, isSubmitting } = form.formState;

  async function readNew() {
    try {
      const current = await rereadCommission(deal.deal_id);
      const isNew = current && (current.id !== shown?.id || current.answer === "accepted");
      if (current !== undefined) setShown(current);
      if (current) onGotOne();
      // A new turn draws the warning again, which takes the focus: not from who went on to a field meanwhile.
      const takesFocus =
        isFocusAround(document.getElementById(id)) || document.activeElement?.closest("[role=alert]");
      setNews(({ turn }) => ({ turn: takesFocus ? turn + 1 : turn, is: isNew ? "changed" : undefined }));
    } catch {
      setNews(({ turn }) => ({ turn, is: "unread" }));
    }
  }

  const submit = form.handleSubmit(async (values) => {
    setFailure(undefined);
    try {
      await recordCommission(deal.deal_id, { commission: toCommissionBody(values), replaces_id: shown?.id ?? null });
    } catch (error) {
      if (error instanceof ApiError && [404, 409].includes(error.status)) {
        if (error.status === 409) await readNew();
        else void reload();
      }
      // It may be the one on the deal now: read before another try, which would take its place.
      if (error instanceof Error && isUnconfirmed(error)) await readNew();
      if (!isLate(error) && error instanceof Error) setFailure(error);
      return;
    }
    await reload();
    toast.success("Comissão registrada.");
    // An answer that is late must not close the sheet of another deal, with what is typed in it.
    if (document.getElementById(id)) onDone();
  });

  const isUnread = news.is === "unread" || news.is === "reading";
  return (
    <FormProvider {...form}>
      <form id={id} noValidate className="space-y-6" onSubmit={submit}>
        {failure && (
          <SaveFailure
            key={news.turn}
            error={failure}
            unconfirmed={maybeDone(failure, recorded, "confira o negócio antes de repetir")}
          >
            {news.is === "changed" && shown && (
              <p>
                Agora ela é {commissionState({ commission: shown }, who)}.
                {shown.answer !== "accepted" && " Se você salvar, a sua entra no lugar."}
              </p>
            )}
            {isUnread && (
              <>
                <p>Não foi possível carregar a comissão atual.</p>
                <Button
                  type="button"
                  variant="outline"
                  className="mt-2 h-11 aria-disabled:opacity-50 md:h-9"
                  aria-disabled={news.is === "reading"}
                  onClick={() => {
                    if (news.is === "reading") return;
                    setNews({ ...news, is: "reading" });
                    void readNew();
                  }}
                >
                  {news.is === "reading" ? "Tentando…" : "Tentar novamente"}
                </Button>
              </>
            )}
          </SaveFailure>
        )}
        {shown && !isUnread && (
          <dl className="text-sm wrap-anywhere">
            <dt className="text-muted-foreground">Comissão registrada</dt>
            <dd className="font-medium">{commissionState({ commission: shown }, who)}</dd>
          </dl>
        )}
        <CommissionFields legend={shown ? "Nova comissão" : "Comissão"} />
        <p className="text-sm wrap-anywhere">
          O Imobflix só registra: não faz pagamento. {who} vê e pode aceitar ou não concordar.
        </p>
        <FormSheetFooter dirty={isDirty} pending={isSubmitting}>
          Salvar
        </FormSheetFooter>
      </form>
    </FormProvider>
  );
}
