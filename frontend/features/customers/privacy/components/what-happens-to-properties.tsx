import { ExternalLink } from "lucide-react";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { propertyFileKinds } from "@/features/customers/shared/components/property-file-kinds";
import type { components } from "@/lib/api/schema";

type Preview = components["schemas"]["AnonymizationPreviewDto"];
type OwnedProperty = Preview["properties"][number];

const kindNames: Record<string, string | undefined> = { ...propertyFileKinds, authorization: "Autorização assinada" };

export function WhatHappensToProperties({ id, preview }: { id: string; preview: Preview }) {
  const { canRead } = usePropertyAccess();
  return (
    <>
      <Properties id={id} preview={preview} />
      <KeptFiles id={`${id}-files`} preview={preview} />
      {canRead && (
        <p>
          Imóveis que já foram desta pessoa e que ela não autorizou anunciar não aparecem aqui, e os textos e arquivos
          deles podem ainda citar o nome dela.
        </p>
      )}
    </>
  );
}

function Properties({ id, preview: { properties, kept_property_files } }: { id: string; preview: Preview }) {
  if (properties.length === 0) return null;
  const erased = properties.filter(({ has_other_owners }) => !has_other_owners);
  const kept = properties.filter(({ has_other_owners }) => has_other_owners);
  const keepsFile = erased.some((property) => kept_property_files.some(({ property_id }) => property_id === property.id));
  return (
    <section aria-labelledby={`${id}-title`} className="space-y-4">
      <h3 id={`${id}-title`} className="text-base font-semibold">
        Imóveis desta pessoa
      </h3>
      {erased.length > 0 && (
        <div id={id} className="space-y-2">
          <p id={`${id}-erased`}>Nestes imóveis não há outro proprietário. Quase tudo é apagado:</p>
          <ul aria-labelledby={`${id}-erased`} className="list-disc space-y-2 pl-5">
            {erased.map((property) => (
              <li key={property.id} className="wrap-anywhere">
                <Name property={property} />
              </li>
            ))}
          </ul>
          <p>
            <strong className="font-semibold">Sai:</strong> endereço, bairro, matrícula, título, descrição, áreas,
            características, condomínio, IPTU, condições de venda e locação, anotações, fotos, arquivos e a
            autorização para anunciar que só esta pessoa deu{keepsFile && ", menos os arquivos da lista abaixo"}.{" "}
            <strong className="font-semibold">Fica:</strong> código, finalidade, categoria, cidade, preços de venda e de aluguel e negócios. O imóvel vai para Fora do mercado e não
            pode mais ser editado.
          </p>
        </div>
      )}
      {kept.length > 0 && (
        <div className="space-y-2">
          <p id={`${id}-kept`}>
            Estes imóveis têm outro proprietário e continuam como estão, com as fotos e os arquivos. Confira se citam quem
            pediu:
          </p>
          <ul aria-labelledby={`${id}-kept`} className="list-disc space-y-2 pl-5">
            {kept.map((property) => (
              <li key={property.id} className="wrap-anywhere">
                {property.is_removed ? (
                  <Name property={property} />
                ) : (
                  <NewTab id={property.id}>
                    <Name property={property} />
                  </NewTab>
                )}
              </li>
            ))}
          </ul>
          <p>Só é apagada a autorização para anunciar que apenas esta pessoa deu, com o arquivo assinado.</p>
        </div>
      )}
    </section>
  );
}

function KeptFiles({ id, preview }: { id: string; preview: Preview }) {
  const { kept_property_files: files, kept_property_photos: photos, properties } = preview;
  const kept = [...new Map([...files, ...photos].map((row) => [row.property_id, row])).values()].map(
    ({ property_id, code, is_removed }) => ({
      id: property_id,
      code,
      is_removed,
      files: files.filter((file) => file.property_id === property_id),
      photos: photos.find((row) => row.property_id === property_id)?.count ?? 0,
    }),
  );
  if (kept.length === 0) return null;
  const withFiles = kept.filter((property) => property.files.length > 0);
  const closes = withFiles.some((property) => properties.some((one) => one.id === property.id && !one.has_other_owners));
  return (
    <section aria-labelledby={`${id}-title`} className="space-y-4">
      <h3 id={`${id}-title`} className="text-base font-semibold">
        {photos.length === 0 ? "Arquivos que ficam" : files.length === 0 ? "Fotos que ficam" : "Arquivos e fotos que ficam"}
      </h3>
      <div id={id} className="space-y-2">
        <p>Podem ter dados desta pessoa. Confira antes de continuar.</p>
        {withFiles.length > 0 && (
          <p>Se precisar, troque antes estes arquivos por uma cópia sem os dados desta pessoa.</p>
        )}
        {closes && (
          <p>O imóvel que ficar sem proprietário não pode mais ser editado: depois, não dá mais para trocar o arquivo.</p>
        )}
        {withFiles.some(({ is_removed }) => is_removed) && (
          <p>Os arquivos de um imóvel removido só abrem depois de restaurar o imóvel.</p>
        )}
      </div>
      <ul aria-labelledby={`${id}-title`} className="space-y-3">
        {kept.map((property) => (
          <li key={property.id} className="space-y-1 wrap-anywhere">
            {property.is_removed ? `${property.code} (removido)` : <NewTab id={property.id}>{property.code}</NewTab>}
            <ul className="list-disc space-y-1 pl-5">
              {property.files.map((file) => (
                <li key={file.id}>
                  {kindNames[file.kind] ?? propertyFileKinds.other}: {file.file_name}
                </li>
              ))}
              {property.photos > 0 && <li>{property.photos === 1 ? "1 foto" : `${property.photos} fotos`}</li>}
            </ul>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Name({ property: { code, title, is_removed } }: { property: OwnedProperty }) {
  return `${code}, ${title}${is_removed ? " (removido)" : ""}`;
}

function NewTab({ id, children }: { id: string; children: React.ReactNode }) {
  return (
    <a href={`/imoveis/${id}`} target="_blank" rel="noopener" className="text-primary underline">
      {children}
      <ExternalLink className="ml-1 inline size-3.5" aria-hidden />
      <span className="sr-only"> (abre em nova aba)</span>
    </a>
  );
}
