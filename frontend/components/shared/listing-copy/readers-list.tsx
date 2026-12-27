"use client";

import { useRef, useState } from "react";
import { useController, useFormContext } from "react-hook-form";
import { failureText } from "@/components/shared/failure-text";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormField } from "@/components/shared/form-field";
import { StateSelect } from "@/components/shared/option-select";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { brokerText, type Broker } from "./broker-text";
import { maxReaders } from "./offer-schema";
import { useDeskWrites } from "./use-desk";

type Problem = { field: "state" | "number"; text: string };

function searchFailure(error: unknown) {
  if (error instanceof ApiError && error.status === 404) return "Não encontramos este CRECI no catálogo. Confira o número com a pessoa.";
  if (error instanceof ApiError && error.detail?.code === "daily_limit_reached") {
    return "Você já procurou 20 CRECIs hoje. Tente amanhã.";
  }
  return error instanceof Error ? failureText(error) : "";
}

export const isSame = (one: Broker["creci"], other: Broker["creci"]) =>
  one.number === other.number && one.state === other.state && one.is_company === other.is_company;

// The names in "Só quem eu escolher", inside the `FormProvider` of a form with `readers`. There is no list to look
// through: each one is found by the whole CRECI. The number typed is of the form too, which is not sent before it is added.
export function ReadersList() {
  const { clearErrors, control, getValues, setValue } = useFormContext<{ readers: Broker[]; creci: string }>();
  const { field, fieldState } = useController({ control, name: "readers" });
  const { onChange, ref, value: readers } = field;
  const { field: typed, fieldState: typedState } = useController({ control, name: "creci" });
  const number = typed.value;
  const { findBroker } = useDeskWrites();
  const [state, setState] = useState("");
  const [problem, setProblem] = useState<Problem>();
  const [isSearching, setSearching] = useState(false);
  const [said, setSaid] = useState("");
  const listRef = useRef<HTMLUListElement>(null);
  const numberRef = useRef<HTMLInputElement>(null);
  const afterRedraw = useAfterRedraw();

  function refuse(text: string, refused: Problem["field"] = "number") {
    setProblem({ field: refused, text });
    numberRef.current?.form?.querySelector<HTMLElement>(`[data-reader-field=${refused}]`)?.focus();
  }

  async function add() {
    if (isSearching) return;
    setSaid("");
    if (!state) return refuse("Escolha o estado.", "state");
    if (!number.trim()) return refuse("Informe o número do CRECI.");
    if (readers.length >= maxReaders) return refuse(`Escolha até ${maxReaders} corretores.`);
    setProblem(undefined);
    setSearching(true);
    try {
      const broker = await findBroker({ number: number.trim(), state });
      const now = getValues("readers");
      if (now.some(({ creci }) => isSame(creci, broker.creci))) return refuse("Este corretor já está na lista.");
      onChange([...now, broker]);
      setValue("creci", "", { shouldDirty: true });
      clearErrors(["readers", "creci"]);
      setSaid(`${broker.professional_name} entrou na lista.`);
      numberRef.current?.focus();
    } catch (error) {
      refuse(searchFailure(error));
    } finally {
      setSearching(false);
    }
  }

  function take(index: number) {
    setSaid(`${readers[index].professional_name} saiu da lista.`);
    onChange(readers.filter((_, other) => other !== index));
    afterRedraw(() => (listRef.current?.querySelectorAll("button")[index] ?? numberRef.current)?.focus());
  }

  return (
    <div className="space-y-4">
      {readers.length > 0 && (
        <ul ref={listRef} aria-label="Quem vê" className="divide-y rounded-lg border px-3 text-sm">
          {readers.map((broker, index) => (
            <li key={brokerText(broker)} className="flex flex-wrap items-center justify-between gap-x-3 py-2">
              <span className="min-w-0 wrap-anywhere">{brokerText(broker)}</span>
              <Button type="button" variant="outline" className="h-11 md:h-9" onClick={() => take(index)}>
                Tirar{" "}<span className="sr-only">{broker.professional_name}</span>
              </Button>
            </li>
          ))}
        </ul>
      )}
      <div className="grid gap-4 sm:grid-cols-2">
        <FormField label="Estado (UF)" error={problem?.field === "state" && problem.text}>
          {(control) => (
            <StateSelect {...control} data-reader-field="state" value={state} onChange={(event) => setState(event.target.value)} />
          )}
        </FormField>
        <FormField label="Número do CRECI" error={problem?.field === "number" ? problem.text : (typedState.error ?? fieldState.error)?.message}>
          {(control) => (
            <Input
              {...control}
              data-reader-field="number"
              ref={(input) => {
                numberRef.current = input;
                ref(input);
                typed.ref(input);
              }}
              value={number}
              maxLength={30}
              autoComplete="off"
              onChange={typed.onChange}
              onKeyDown={(event) => {
                if (event.key !== "Enter") return;
                // Enter here looks for the broker, and does not send the form.
                event.preventDefault();
                void add();
              }}
            />
          )}
        </FormField>
      </div>
      <Button type="button" variant="outline" className="h-11 aria-disabled:opacity-50 md:h-9" aria-disabled={isSearching} onClick={() => void add()}>
        {isSearching ? "Procurando…" : "Adicionar"}
      </Button>
      <p role="status" className="sr-only">
        {said}
      </p>
    </div>
  );
}
