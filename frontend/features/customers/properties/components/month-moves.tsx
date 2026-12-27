import { businessDate } from "@/components/shared/business-date";
import { FormField } from "@/components/shared/form-field";
import { Button } from "@/components/ui/button";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { ApiError } from "@/lib/api/client";
import type { useMonthMoves } from "../api/use-rental-months";
import { currentMonth, monthTitle, moveTexts } from "./month-texts";

type Moves = ReturnType<typeof useMonthMoves>;

// A refusal of what was typed is said by the save, in its field.
const isRefusal = (error: Error | null) => error instanceof ApiError && error.status < 500;

// Nothing is saved before the months that change were on the screen.
export async function sawMoves(ref: React.RefObject<HTMLElement | null>, moves: Moves, isAsked: boolean) {
  if (!isAsked || moves.isSuccess) return true;
  const { data, error } = await moves.refetch({ cancelRefetch: false });
  if (isRefusal(error) || data?.length === 0) return true;
  ref.current?.focus();
  return false;
}

export function FromMonth({
  label,
  months,
  error,
  ...props
}: Omit<React.ComponentProps<"select">, "size"> & { label: string; months: string[]; error: string | undefined }) {
  const current = currentMonth(businessDate());
  return (
    <FormField
      label={label}
      help="Os meses anteriores a ele não mudam. Um mês passado que já tem registro não aparece aqui."
      error={error}
    >
      {(field) => (
        <NativeSelect {...field} {...props}>
          {months.toReversed().map((month) => (
            <NativeSelectOption key={month} value={month}>
              {monthTitle(month)}
              {month === current && " (mês atual)"}
            </NativeSelectOption>
          ))}
        </NativeSelect>
      )}
    </FormField>
  );
}

// Always there, so that it is read when it fills.
export function MonthMoves({ ref, moves, isAsked }: { ref: React.Ref<HTMLDivElement>; moves: Moves; isAsked: boolean }) {
  const { data, error, isFetching, refetch } = moves;
  const hasFailed = error && !isRefusal(error) && !isFetching;
  return (
    <div ref={ref} tabIndex={-1} className="space-y-2 text-sm empty:sr-only">
      <div role="status" className="space-y-2 empty:sr-only">
        {isAsked && isFetching && <p>Calculando os meses que mudam…</p>}
        {isAsked && hasFailed && <p>Não foi possível calcular os meses que mudam. Nada foi salvo.</p>}
        {isAsked && !isFetching && data && (
          <>
            <p className="font-semibold">{data.length > 0 ? "Ao salvar, estes meses mudam:" : "Nenhum mês muda ao salvar."}</p>
            {data.length > 0 && (
              <ul className="space-y-2 tabular-nums">
                {moveTexts(data).map(({ months, changes }) => (
                  <li key={months}>
                    <span className="font-medium">{months}</span>
                    {changes.map((change) => (
                      <span key={change} className="block">
                        {change}
                      </span>
                    ))}
                  </li>
                ))}
              </ul>
            )}
          </>
        )}
      </div>
      {isAsked && hasFailed && (
        <Button variant="outline" type="button" className="h-11 md:h-9" onClick={() => void refetch()}>
          Calcular de novo
        </Button>
      )}
    </div>
  );
}
