// For a long text that the person typed and that comes back over what was read again: the field says that it changed, and what is
// saved now is below, so that nobody replaces it without seeing it.
export type ChangedText = { saved: string };

export const changedText = (before: string | null | undefined, now: string | null | undefined): ChangedText | undefined =>
  (before ?? "") === (now ?? "") ? undefined : { saved: now ?? "" };

export const changedHelp = ({ saved }: ChangedText) =>
  saved
    ? "Este texto mudou em outro lugar. Ao salvar, o seu fica no lugar do que está abaixo."
    : "Este texto foi apagado em outro lugar. Ao salvar, o seu volta a aparecer.";

export function SavedText({ changed }: { changed?: ChangedText }) {
  if (!changed?.saved) return null;
  return (
    <div className="space-y-1 border-l-2 pl-3 text-sm">
      <p className="font-medium">Salvo agora</p>
      <p className="whitespace-pre-wrap wrap-anywhere">{changed.saved}</p>
    </div>
  );
}
