import { ExternalLink } from "lucide-react";
import { formatDateTime } from "@/components/shared/date-time";
import { unitName } from "@/components/shared/property-text";
import { usePropertyAccess } from "@/features/customers/shared/api/use-property-access";
import { propertyFileKinds } from "@/features/customers/shared/components/property-file-kinds";
import type { components } from "@/lib/api/schema";
import { useCurrentUser } from "@/lib/session";

type Preview = Pick<
  components["schemas"]["AnonymizationPreviewDto"],
  | "properties"
  | "erased_property_authorizations"
  | "erased_rental_files"
  | "leaving_units"
  | "kept_property_authorizations"
  | "kept_property_files"
  | "kept_property_photos"
  | "rentals_with_money"
> &
  // Not in what an agency confirms: nothing is on the way to one.
  Partial<Pick<components["schemas"]["AnonymizationPreviewDto"], "erases_waiting_files">>;
type AuthorizationCount = Preview["kept_property_authorizations"][number];
type OwnedProperty = Preview["properties"][number];

export const leftTheAgency = "saiu da imobiliária";
const closedToAll = "O que é de um imóvel que saiu da imobiliária não pode mais ser aberto nem trocado aqui.";

const copiedTitle = (
  <p>Os negócios ligados a estes imóveis guardam uma cópia do título. Confira se ela cita a pessoa.</p>
);

const kindNames: Record<string, string | undefined> = { ...propertyFileKinds, authorization: "Autorização assinada" };

// Off, only who has something here reads of an area that they may never have seen.
export function useTellsOfFormerOwners(preview: Preview) {
  const { isOn } = usePropertyAccess();
  const { properties, erases_waiting_files, erased_rental_files, rentals_with_money } = preview;
  const authorizations = [...preview.erased_property_authorizations, ...preview.kept_property_authorizations];
  const kept = [...preview.kept_property_files, ...preview.kept_property_photos];
  const any = [properties, erased_rental_files, rentals_with_money ?? [], authorizations, kept].some((list) => list.length > 0);
  return isOn || any || Boolean(erases_waiting_files);
}

export function WhatHappensToProperties({ id, preview }: { id: string; preview: Preview }) {
  const tellsOfFormerOwners = useTellsOfFormerOwners(preview);
  return (
    <>
      <Properties id={id} preview={preview} />
      {preview.erases_waiting_files && (
        <p id={`${id}-waiting`}>
          As fotos e os arquivos dos imóveis desta pessoa que ainda estão chegando da imobiliária também são apagados.
        </p>
      )}
      <Authorizations id={`${id}-authorizations`} preview={preview} />
      <RentalFiles id={`${id}-rentals`} preview={preview} />
      <RentalMoney id={`${id}-money`} preview={preview} />
      <LeavingUnits id={`${id}-units`} units={preview.leaving_units} />
      <KeptFiles id={`${id}-files`} preview={preview} />
      {tellsOfFormerOwners && (
        <p id={`${id}-former`}>
          Imóveis que já foram desta pessoa e que ela não autorizou anunciar não aparecem aqui, e os textos e arquivos
          deles podem ainda citar o nome dela.
        </p>
      )}
    </>
  );
}

function Properties({ id, preview }: { id: string; preview: Preview }) {
  const { canRead } = usePropertyAccess();
  const hasAdTexts = useCurrentUser().data?.ad_texts_enabled === true;
  const { properties, kept_property_files, erased_property_authorizations } = preview;
  if (properties.length === 0) return null;
  const erased = properties.filter(({ has_other_owners }) => !has_other_owners);
  const kept = properties.filter(({ has_other_owners }) => has_other_owners);
  const keepsFile = erased.some((property) => kept_property_files.some(({ property_id }) => property_id === property.id));
  const losesAuthorization = kept.some((property) =>
    erased_property_authorizations.some(({ property_id }) => property_id === property.id),
  );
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
            características, condomínio, IPTU, condições de venda e locação, anotações,{" "}
            {hasAdTexts && "textos do anúncio, "}fotos, arquivos e a autorização para anunciar que só esta pessoa
            deu{keepsFile && ", menos os arquivos da lista abaixo"}.{" "}
            <strong className="font-semibold">Fica:</strong> código, finalidade, categoria, cidade, preços de venda e de
            aluguel e negócios. O imóvel vai para Fora do mercado e não pode mais ser editado.
          </p>
          {copiedTitle}
        </div>
      )}
      {kept.length > 0 && (
        <div className="space-y-2">
          <p id={`${id}-kept`}>
            Estes imóveis têm outro proprietário e continuam como estão, com as fotos e os arquivos
            {losesAuthorization && ", menos as autorizações apagadas da lista abaixo"}.{" "}
            {canRead && !kept.every(({ has_left }) => has_left)
              ? "Confira se citam quem pediu:"
              : "Eles podem citar esta pessoa:"}
          </p>
          <ul aria-labelledby={`${id}-kept`} className="list-disc space-y-2 pl-5">
            {kept.map((property) => (
              <li key={property.id} className="wrap-anywhere">
                <PropertyLink id={property.id} property={property}>
                  <Name property={property} />
                </PropertyLink>
              </li>
            ))}
          </ul>
          {copiedTitle}
        </div>
      )}
    </section>
  );
}

function Authorizations({ id, preview }: { id: string; preview: Preview }) {
  const { erased_property_authorizations: erased, kept_property_authorizations: kept } = preview;
  if (erased.length + kept.length === 0) return null;
  return (
    <section aria-labelledby={`${id}-title`} className="space-y-4">
      <h3 id={`${id}-title`} className="text-base font-semibold">
        Autorizações para anunciar
      </h3>
      <div id={id} className="space-y-4">
        {erased.length > 0 && (
          <div className="space-y-2">
            <p id={`${id}-erased`}>
              A autorização que só esta pessoa deu é apagada, também em imóvel que não é mais dela:
            </p>
            <AuthorizationCounts labelledBy={`${id}-erased`} rows={erased} />
          </div>
        )}
        {kept.length > 0 && (
          <div className="space-y-2">
            <p id={`${id}-kept`}>
              {kept.some(({ signed_files }) => signed_files > 0)
                ? "A autorização que outra pessoa também deu continua. O nome desta sai do cadastro, mas o arquivo assinado fica como está, com os dados dela:"
                : "A autorização que outra pessoa também deu continua, sem o nome desta:"}
            </p>
            <AuthorizationCounts labelledBy={`${id}-kept`} rows={kept} />
          </div>
        )}
      </div>
    </section>
  );
}

function AuthorizationCounts({ labelledBy, rows }: { labelledBy: string; rows: AuthorizationCount[] }) {
  return (
    <ul aria-labelledby={labelledBy} className="list-disc space-y-2 pl-5">
      {rows.map((row) => (
        <li key={row.property_id} className="wrap-anywhere">
          <PropertyLink id={row.property_id} property={row}>
            {row.code}
            {whereItWent(row)}
          </PropertyLink>
          : {countText(row)}
        </li>
      ))}
    </ul>
  );
}

function countText({ count, signed_files }: AuthorizationCount) {
  const total = count === 1 ? "1 autorização" : `${count} autorizações`;
  if (signed_files === 0) return total;
  if (signed_files < count) return `${total}, ${signed_files} com arquivo assinado`;
  return `${total}, com ${count === 1 ? "o arquivo assinado" : "os arquivos assinados"}`;
}

const rentalFileKinds = { contract: "Contrato", inspection: "Vistoria" };

// Of rentals that ended more than 5 years ago. The name of the file never comes: it may have the one of another party.
function RentalFiles({ id, preview: { erased_rental_files: files } }: { id: string; preview: Preview }) {
  const { canRead } = usePropertyAccess();
  if (files.length === 0) return null;
  const isMixed = new Set(files.map(({ has_left }) => has_left)).size > 1;
  return (
    <section aria-labelledby={`${id}-title`} className="space-y-2">
      <h3 id={`${id}-title`} className="text-base font-semibold">
        Arquivos de locações
      </h3>
      <div id={id} className="space-y-2">
        <p id={`${id}-erased`}>
          {canRead && !files.every(({ has_left }) => has_left)
            ? "Estes arquivos são apagados, também para as outras pessoas da locação. Guarde uma cópia antes, se precisar:"
            : "Estes arquivos são apagados, também para as outras pessoas da locação. Você não consegue abri-los agora. Se precisar de uma cópia, não apague ainda:"}
        </p>
        <ul aria-labelledby={`${id}-erased`} className="list-disc space-y-2 pl-5">
          {files.map((file) => (
            <li key={file.id} className="wrap-anywhere">
              <PropertyLink id={file.property_id} property={{ ...file, is_removed: file.is_property_removed }}>
                {file.code}
                {whereItWent({ ...file, is_removed: file.is_property_removed })}
              </PropertyLink>
              : {rentalFileKinds[file.kind]}, enviado em {formatDateTime(file.sent_at)}
            </li>
          ))}
        </ul>
        {canRead && isMixed && <p>{closedToAll}</p>}
      </div>
    </section>
  );
}

// Also with the units turned off: the number of a unit leads to who bought it.
function LeavingUnits({ id, units }: { id: string; units: Preview["leaving_units"] }) {
  if (units.length === 0) return null;
  const reservations = units.reduce((total, { reservation_ids }) => total + reservation_ids.length, 0);
  return (
    <section aria-labelledby={`${id}-title`} className="space-y-2">
      <h3 id={`${id}-title`} className="text-base font-semibold">
        Unidades que saem do negócio ({units.length})
      </h3>
      <div id={id} className="space-y-2">
        <ul aria-labelledby={`${id}-title`} className="list-disc space-y-2 pl-5">
          {units.map((unit) => (
            <li key={unit.id} className="wrap-anywhere">
              {unitName(unit)}, {unit.development_name}
            </li>
          ))}
        </ul>
        {reservations > 0 && <p>Reservas que perdem o negócio: {reservations}.</p>}
      </div>
    </section>
  );
}

const nothingMore = "Depois de anonimizar, nada mais pode ser registrado nela.";

// It refuses nothing. Two rentals of one property may come, and none says of whom the money is.
function RentalMoney({ id, preview: { rentals_with_money: rentals } }: { id: string; preview: Preview }) {
  if (!rentals?.length) return null;
  return (
    <section aria-labelledby={`${id}-title`} className="space-y-2">
      <h3 id={`${id}-title`} className="text-base font-semibold">
        Dinheiro de locações
      </h3>
      <ul id={id} aria-labelledby={`${id}-title`} className="list-disc space-y-2 pl-5">
        {rentals.map((rental, index) => (
          <li key={index} className="space-y-1 wrap-anywhere">
            <p>
              {rental.is_party ? "Locação" : "Locação anterior"} do imóvel{" "}
              <PropertyLink id={rental.property_id} property={{ ...rental, is_removed: rental.is_property_removed }}>
                {rental.code}
                {whereItWent({ ...rental, is_removed: rental.is_property_removed })}
              </PropertyLink>
              :
            </p>
            {rental.has_money_to_transfer && <p>Ainda há dinheiro a repassar nesta locação. {nothingMore}</p>}
            {rental.has_excess_to_return && (
              <p>Ainda há dinheiro a devolver ao inquilino nesta locação. {nothingMore}</p>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

function KeptFiles({ id, preview }: { id: string; preview: Preview }) {
  const { canRead } = usePropertyAccess();
  const { kept_property_files: files, kept_property_photos: photos, properties } = preview;
  const kept = [...new Map([...files, ...photos].map((row) => [row.property_id, row])).values()].map(
    ({ property_id, code, has_left, is_removed }) => ({
      id: property_id,
      code,
      has_left,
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
        {canRead && !kept.every(({ has_left }) => has_left) ? (
          <>
            <p>Podem ter dados desta pessoa. Confira antes de continuar.</p>
            {withFiles.length > 0 && (
              <p>Se precisar, troque antes estes arquivos por uma cópia sem os dados desta pessoa.</p>
            )}
            {closes && (
              <p>
                O imóvel que ficar sem proprietário não pode mais ser editado: depois, não dá mais para trocar o arquivo.
              </p>
            )}
            {withFiles.some(({ is_removed }) => is_removed) && (
              <p>Os arquivos de um imóvel removido só abrem depois de restaurar o imóvel.</p>
            )}
            {kept.some(({ has_left }) => has_left) && (
              <p>{closedToAll}</p>
            )}
          </>
        ) : (
          <p>
            {files.length === 0
              ? "As fotos dos imóveis continuam guardadas"
              : `Os arquivos ${photos.length > 0 ? "e as fotos " : ""}dos imóveis continuam guardados`}{" "}
            e podem ter dados desta pessoa.
          </p>
        )}
      </div>
      <ul aria-labelledby={`${id}-title`} className="space-y-3">
        {kept.map((property) => (
          <li key={property.id} className="space-y-1 wrap-anywhere">
            <PropertyLink id={property.id} property={property}>
              {property.code}
              {whereItWent(property)}
            </PropertyLink>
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

type Place = Pick<OwnedProperty, "has_left" | "is_removed">;

const whereItWent = ({ has_left, is_removed }: Place) =>
  has_left ? ` (${leftTheAgency})` : is_removed ? " (removido)" : "";

function Name({ property }: { property: OwnedProperty }) {
  return `${property.code}, ${property.title}${whereItWent(property)}`;
}

// The lists do not depend on the area being on: what is erased never comes back. Only the link does.
function PropertyLink({ id, property, children }: { id: string; property: Place; children: React.ReactNode }) {
  const { canRead } = usePropertyAccess();
  if (!canRead || property.has_left || property.is_removed) return children;
  return (
    <a href={`/imoveis/${id}`} target="_blank" rel="noopener" className="text-primary underline">
      {children}{" "}
      <ExternalLink className="inline size-3.5" aria-hidden />
      <span className="sr-only">(abre em nova aba)</span>
    </a>
  );
}
