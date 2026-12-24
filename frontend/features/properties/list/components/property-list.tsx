import Link from "next/link";
import { StatusBadge } from "@/components/shared/status-badge";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import type { PropertySummary } from "../../shared/api/use-properties";
import { PriceText } from "../../shared/components/price-text";
import { mainFeatures } from "../../shared/format";
import { statuses } from "../../shared/options";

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
                  <Link
                    href={`/imoveis/${property.id}`}
                    className="line-clamp-2 text-primary underline wrap-anywhere"
                  >
                    {property.title}
                  </Link>
                  <p className="text-muted-foreground tabular-nums">{property.code}</p>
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
                  <StatusBadge status={statuses[property.status]} />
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
                <div className="flex flex-wrap items-center gap-2 text-sm">
                  <StatusBadge status={statuses[property.status]} />
                  <span className="text-muted-foreground tabular-nums">{property.code}</span>
                </div>
                <Link
                  href={`/imoveis/${property.id}`}
                  className="font-semibold text-primary underline after:absolute after:inset-0 after:rounded-xl"
                >
                  <span className="line-clamp-2 wrap-anywhere">{property.title}</span>
                </Link>
                <p className="line-clamp-2 text-sm wrap-anywhere">
                  {property.district}, {property.city}
                </p>
                <PriceText property={property} />
                {features && <p className="text-sm tabular-nums">{features}</p>}
              </Card>
            </li>
          );
        })}
      </ul>
    </>
  );
}
