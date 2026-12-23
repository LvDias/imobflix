export function SupportContact() {
  const email = process.env.NEXT_PUBLIC_SUPPORT_EMAIL;
  return (
    <>
      Fale com o{" "}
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
