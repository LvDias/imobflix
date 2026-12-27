import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { SearchX } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { StateSelect } from "@/components/shared/option-select";
import { SubmitButton } from "@/components/shared/submit-button";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { useCheckSearch, type Search } from "../api/use-checks";
import { searchSchema } from "../schemas/search";
import { CheckRows, LoadingChecks } from "./check-rows";
import { hasStatus, tooMany } from "./check-texts";

// The number stays here: never in the address, nor in the history of the browser.
export function CheckSearch() {
  const [asked, setAsked] = useState<Search>();
  const { data: rows, error, isError, isFetching, refetch } = useCheckSearch(asked);
  const { formState, handleSubmit, register } = useForm({
    resolver: zodResolver(searchSchema),
    defaultValues: { state: "", number: "" },
  });
  const refused = error instanceof ApiError && error.status === 422 ? error.detail : undefined;
  const refusalOf = (field: keyof Search) => (refused?.field === field ? refused.message : undefined);

  const submit = handleSubmit((search) => {
    if (search.state === asked?.state && search.number === asked.number) void refetch();
    else setAsked(search);
  });

  return (
    <>
      <form noValidate method="post" onSubmit={submit} className="grid gap-4 md:max-w-xl md:grid-cols-2">
        <FormField label="Estado (UF)" error={formState.errors.state?.message ?? refusalOf("state")}>
          {(field) => <StateSelect {...field} {...register("state")} />}
        </FormField>
        <FormField label="Número do CRECI" error={formState.errors.number?.message ?? refusalOf("number")}>
          {(field) => (
            <Input {...field} {...register("number")} autoComplete="off" autoCapitalize="none" spellCheck={false} className="font-mono" />
          )}
        </FormField>
        <p className="text-sm text-muted-foreground md:col-span-2">
          Digite o número completo. A busca só encontra quem já foi conferido, recusado ou suspenso, também por um número que a
          pessoa usou antes.
        </p>
        <SubmitButton pending={isFetching} pendingLabel="Buscando…">
          Buscar
        </SubmitButton>
      </form>
      {hasStatus(error, 429) ? (
        <FormAlert>{tooMany("Muitas buscas", error)}</FormAlert>
      ) : (
        isError &&
        !refused?.field && (
          <ErrorState description="Não foi possível carregar os pedidos." retrying={isFetching} onRetry={() => void refetch()} />
        )
      )}
      <p role="status" className="sr-only">
        {!isError && !isFetching && rows && rows.length > 0 && (rows.length === 1 ? "1 inscrição" : `${rows.length} inscrições`)}
      </p>
      {asked && !rows && !isError && <LoadingChecks />}
      {!isError && rows?.length === 0 && (
        <div role="status">
          <EmptyState icon={SearchX} title="Nenhuma inscrição decidida com este número neste estado." />
        </div>
      )}
      {!isError && rows && rows.length > 0 && <CheckRows list="buscar" rows={rows} isReading={isFetching} />}
    </>
  );
}
