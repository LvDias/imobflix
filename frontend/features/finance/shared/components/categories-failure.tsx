import { useFormState, type Control, type FieldValues } from "react-hook-form";
import { ErrorState } from "@/components/shared/error-state";
import { focusOnMount } from "@/components/shared/failure-text";
import type { useCatalog } from "../api/use-catalog";

export function CategoriesFailure<Input extends FieldValues, Output>({
  control,
  query,
}: {
  control: Control<Input, unknown, Output>;
  query: ReturnType<typeof useCatalog>;
}) {
  const { errors, submitCount } = useFormState({ control });
  const names = Object.keys(errors);
  // Nothing else to correct: what stops "Salvar" is this list.
  const stops = names.length > 0 && names.every((name) => name.endsWith("category"));
  return (
    <ErrorState
      key={submitCount}
      ref={stops ? focusOnMount : undefined}
      description="Não foi possível carregar as categorias deste livro."
      retrying={query.isFetching}
      onRetry={() => void query.refetch()}
    />
  );
}
