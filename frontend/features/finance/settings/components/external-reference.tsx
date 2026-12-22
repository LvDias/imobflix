export function ExternalReference({ text }: { text?: string | null }) {
  if (!text) return null;
  return <p className="text-sm wrap-anywhere text-muted-foreground">Referência externa: {text}</p>;
}
