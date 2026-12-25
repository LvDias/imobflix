import { notFound } from "next/navigation";
import { legalVersions, versionText } from "@/lib/legal";
import { legalTexts, type LegalDocument, type LegalText } from "@/lib/legal-texts";
import { LegalFooter, LegalLink, LegalPage } from "./legal-page";
import { legalPages } from "./legal-pages";
import { PageHeader } from "./page-header";

// The one in force, with the way to the others.
export function LegalInForce({ document }: { document: LegalDocument }) {
  return (
    <LegalPage
      document={document}
      texts={Object.fromEntries(
        legalVersions.map(({ number }) => [number, <LegalBody key={number} text={legalTexts[number][document]} />]),
      )}
    />
  );
}

export function LegalOfVersion({ document, number }: { document: LegalDocument; number: string }) {
  const version = legalVersions.find((version) => version.number === number);
  if (!version) notFound();
  return (
    <>
      <PageHeader title={legalPages[document].title} description={versionText(version)} />
      <LegalBody text={legalTexts[number][document]} />
      <LegalFooter document={document} number={number}>
        <p>
          <LegalLink href={legalPages[document].href}>Ver a versão em vigor</LegalLink>
        </p>
      </LegalFooter>
    </>
  );
}

export function LegalBody({ text }: { text: LegalText }) {
  return text.map(({ title, body }, index) => (
    <section key={index} className="space-y-3 wrap-anywhere">
      {title && <h2 className="text-lg font-semibold">{title}</h2>}
      {body.map((block, index) =>
        typeof block === "string" ? (
          <p key={index}>{block}</p>
        ) : (
          <ul key={index} className="list-disc space-y-1 pl-5">
            {block.map((line) => (
              <li key={line}>{line}</li>
            ))}
          </ul>
        ),
      )}
    </section>
  ));
}
