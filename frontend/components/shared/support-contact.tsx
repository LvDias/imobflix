export function SupportContact({ inSentence = false }: { inSentence?: boolean }) {
  const email = process.env.NEXT_PUBLIC_SUPPORT_EMAIL;
  return (
    <>
      {inSentence ? "fale" : "Fale"} com o{" "}
      {email ? (
        <a href={`mailto:${email}`} className="text-primary underline">
          suporte
        </a>
      ) : (
        "suporte"
      )}
      .
    </>
  );
}

// For who is signed out: a mailto may open nothing, so the address is in sight.
export function SupportAddress() {
  const email = process.env.NEXT_PUBLIC_SUPPORT_EMAIL;
  if (!email) return <SupportContact />;
  return (
    <>
      Escreva para{" "}
      <a href={`mailto:${email}`} className="wrap-anywhere text-primary underline">
        {email}
      </a>
      .
    </>
  );
}

const supportText = "Fale com o suporte.";

// A message of the API, with its last sentence as the link.
export function SupportText({ text }: { text: string }) {
  if (!text.endsWith(supportText)) return text;
  return (
    <>
      {text.slice(0, -supportText.length)}
      <SupportContact />
    </>
  );
}
