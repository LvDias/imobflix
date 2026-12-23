"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { parseAsInteger, useQueryState } from "nuqs";
import { useForm } from "react-hook-form";
import { FormField } from "@/components/shared/form-field";
import { submitFailed } from "@/components/shared/messages";
import { formatMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { FinanceBlock } from "../../shared/components/finance-block";
import { useSimulation, type CardDebtList } from "../api/debts";
import { extraSchema } from "../schemas/debts";
import { currentPlanText, simulationText } from "../texts";

export function PayoffSimulator({ bookId, plan }: { bookId: string; plan: CardDebtList["plan"] }) {
  const [typed, setTyped] = useQueryState("extra", parseAsInteger);
  const shown = typed ? formatMoney(Math.abs(typed)) : "";
  const extra = typed && typed > 0 && extraSchema.safeParse({ extra: shown }).success ? typed : null;
  const simulation = useSimulation(bookId, extra);
  const form = useForm({ resolver: zodResolver(extraSchema), values: { extra: extra ? shown : "" } });

  const simulate = ({ extra: next }: { extra: number | null }) => {
    if (next === extra && next !== null) void simulation.refetch();
    else void setTyped(next);
  };

  return (
    <section aria-labelledby="simulador" className="space-y-4 rounded-xl border bg-card p-4">
      <h3 id="simulador" className="text-sm font-semibold">
        E se você pagar mais por mês?
      </h3>
      <form
        noValidate
        method="post"
        onSubmit={(event) => void form.handleSubmit(simulate)(event)}
        className="space-y-3 md:max-w-sm"
      >
        <FormField
          label="Pagamento extra por mês em reais (opcional)"
          help="É só uma simulação. Nada é salvo."
          error={form.formState.errors.extra?.message}
        >
          {(control) => <MoneyField {...control} {...form.register("extra")} />}
        </FormField>
        <Button type="submit" variant="outline" className="h-11 max-md:w-full md:h-9">
          Simular
        </Button>
      </form>
      <div aria-live="polite" className="space-y-1 text-sm">
        {extra === null ? (
          <p className="font-semibold">{currentPlanText(plan)}</p>
        ) : (
          <FinanceBlock query={simulation} errorText={submitFailed} skeleton={<Skeleton className="h-10 w-full" />}>
            {(result) => (
              <>
                <p className="font-semibold">{simulationText(extra, result)}</p>
                <p className="text-muted-foreground">A lista abaixo mostra o ritmo atual, sem o extra.</p>
              </>
            )}
          </FinanceBlock>
        )}
      </div>
      <p className="text-sm text-muted-foreground">
        O extra vai primeiro para a maior taxa. Quando uma dívida acaba, o valor dela passa para a próxima.
      </p>
    </section>
  );
}
