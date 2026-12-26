import { Copy, EyeOff, PackageOpen } from "lucide-react";
import Link from "next/link";
import { StatusBadge, type Status } from "@/components/shared/status-badge";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCurrentUser } from "@/lib/session";
import type { PropertySummary } from "../../shared/api/use-properties";
import { PriceText } from "../../shared/components/price-text";
import { formatPlace, mainFeatures } from "../../shared/format";
import { statuses } from "../../shared/options";

const repeated: Status = { label: "Pode ser repetido", icon: Copy, tone: "warning" };
const arrivedNow: Status = { label: "Chegou agora", icon: PackageOpen, tone: "muted" };

export function PropertyList({ properties }: { properties: PropertySummary[] }) {
  return (
    <>
      <Card className="hidden py-0 lg:block">
        <Table>
          <TableCaption className="sr-only">Imóveis</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead>Imóvel</TableHead>
              <TableHead>Bairro</TableHead>
              <TableHead className="text-right">Preço</TableHead>
              <TableHead>Características</TableHead>
              <TableHead>Situação</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {properties.map((property) => (
              <TableRow key={property.id}>
                <TableCell className="min-w-48 whitespace-normal">
                  <div className="flex items-start gap-3">
                    <Cover property={property} />
                    <div className="min-w-0">
                      <Link
                        href={`/imoveis/${property.id}`}
                        className="line-clamp-2 text-primary underline wrap-anywhere"
                      >
                        {property.title}
                      </Link>
                      <p className="text-muted-foreground tabular-nums">{property.code}</p>
                      <Captor property={property} />
                    </div>
                  </div>
                </TableCell>
                <TableCell className="min-w-32 whitespace-normal wrap-anywhere">
                  <p className="line-clamp-2">{property.district}</p>
                  <p className="line-clamp-2 text-muted-foreground">{property.city}</p>
                </TableCell>
                <TableCell className="text-right whitespace-normal">
                  <PriceText property={property} />
                </TableCell>
                <TableCell className="whitespace-normal tabular-nums">{mainFeatures(property)}</TableCell>
                <TableCell>
                  <div className="flex flex-col items-start gap-2">
                    <StatusBadge status={statuses[property.status]} />
                    {property.may_be_repeated && <StatusBadge status={repeated} />}
                    {property.is_new_arrival && <StatusBadge status={arrivedNow} />}
                  </div>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Card>
      <ul className="space-y-3 lg:hidden">
        {properties.map((property) => {
          const features = mainFeatures(property);
          return (
            <li key={property.id}>
              <Card className="relative gap-2 p-4">
                <Cover property={property} />
                <div className="flex flex-wrap items-center gap-2 text-sm">
                  {/* The usual one says nothing new in each card. In the table, the column asks for it. */}
                  {property.status === "available" ? (
                    <span className="sr-only">{statuses.available.label}</span>
                  ) : (
                    <StatusBadge status={statuses[property.status]} />
                  )}
                  {property.may_be_repeated && <StatusBadge status={repeated} />}
                  {property.is_new_arrival && <StatusBadge status={arrivedNow} />}
                  <span className="text-muted-foreground tabular-nums">{property.code}</span>
                </div>
                <Link
                  href={`/imoveis/${property.id}`}
                  className="font-semibold text-primary underline after:absolute after:inset-0 after:rounded-xl"
                >
                  <span className="line-clamp-2 wrap-anywhere">{property.title}</span>
                </Link>
                <p className="line-clamp-2 text-sm wrap-anywhere">
                  {formatPlace(property)}
                </p>
                <PriceText property={property} />
                {features && <p className="text-sm tabular-nums">{features}</p>}
                <Captor property={property} />
              </Card>
            </li>
          );
        })}
      </ul>
    </>
  );
}

// Only in an agency.
function Captor({ property: { listing } }: { property: PropertySummary }) {
  const isOwner = useCurrentUser().data?.workspace?.role === "owner";
  if (!listing) return null;
  const { belongs_to, captor, is_captor } = listing;
  const name = captor?.name ?? "Ninguém";
  if (belongs_to === "captor" && is_captor) {
    return (
      <p className="flex items-start gap-1.5 text-sm text-muted-foreground">
        <EyeOff className="mt-0.5 size-4 shrink-0" aria-hidden />
        {isOwner ? "Seu. Só você e os administradores veem." : "Seu. Só você, o titular e os administradores veem."}
      </p>
    );
  }
  return (
    <p className="text-sm text-muted-foreground wrap-anywhere">
      {belongs_to === "captor" ? `De ${name}, como captador` : `Captador: ${name}${is_captor ? " (você)" : ""}`}
    </p>
  );
}

// The title beside it already says which property it is.
function Cover({ property: { cover } }: { property: PropertySummary }) {
  const smallest = cover?.versions[0];
  if (!smallest) return null;
  // The browser asks the storage directly: the image cache of Next would keep a copy.
  // eslint-disable-next-line @next/next/no-img-element
  return <img src={smallest.url} alt="" loading="lazy" className="h-15 w-20 shrink-0 rounded-md object-cover" />;
}
