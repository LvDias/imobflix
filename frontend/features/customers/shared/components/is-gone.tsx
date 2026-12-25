import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { ApiError } from "@/lib/api/client";

// The follow-up is there, but no longer as the person saw it when the sheet opened. The API sends the sentence.
export const isChanged = (error: unknown): error is ApiError =>
  error instanceof ApiError && error.status === 409 && error.detail?.code === "refused";

export const isGone = (error: unknown) =>
  error instanceof ApiError && [404, 409].includes(error.status) && !isChanged(error);

export const goneText = (error: unknown) =>
  error instanceof ApiError && error.status === 409
    ? "Este follow-up já foi concluído ou mudou em outro lugar. Confira na lista."
    : "Este follow-up já foi concluído ou removido.";

// In the sheet, which stays open so that what was typed can be copied.
export function GoneAlert({ error }: { error: unknown }) {
  return (
    <div ref={focusOnMount} tabIndex={-1}>
      <FormAlert>
        <p>{isChanged(error) ? failureText(error) : goneText(error)}</p>
        <p>O que você digitou não foi salvo. Se precisar do texto, copie antes de fechar.</p>
      </FormAlert>
    </div>
  );
}
