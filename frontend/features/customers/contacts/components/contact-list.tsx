import { PackageOpen } from "lucide-react";
import Link from "next/link";
import { formatInternationalPhone } from "@/components/shared/international-phone";
import { StatusBadge } from "@/components/shared/status-badge";
import { WhatsappLink } from "@/components/shared/whatsapp-link";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LabelBadges, maxLabelsInCard } from "@/features/customers/shared/components/label-badge";
import type { ContactSummary } from "../api/use-contacts";
import { ContactTags, ProfileBadges } from "./contact-tags";

const missing = <span className="text-muted-foreground">Não informado</span>;

const arrivedNow = <StatusBadge status={{ label: "Chegou agora", icon: PackageOpen, tone: "muted" }} />;

export function ContactList({
  contacts,
  caption,
  arrived = false,
}: {
  contacts: ContactSummary[];
  caption: string;
  arrived?: boolean;
}) {
  return (
    <>
      <Card className="hidden py-0 md:block">
        <Table>
          <TableCaption className="sr-only">{caption}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead>Nome</TableHead>
              <TableHead>WhatsApp</TableHead>
              <TableHead className="hidden xl:table-cell">E-mail</TableHead>
              <TableHead>Perfis</TableHead>
              <TableHead>Etiquetas</TableHead>
              <TableHead>Primeiro contato</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {contacts.map(({ id, name, whatsapp, email, profiles, labels, first_contact_on }) => (
              <TableRow key={id} className="h-10">
                <TableCell className="min-w-48 whitespace-normal">
                  <Link href={`/clientes/${id}`} className="line-clamp-2 text-primary underline wrap-anywhere">
                    {name}
                  </Link>
                  {arrived && arrivedNow}
                </TableCell>
                <TableCell className="tabular-nums">
                  {whatsapp ? (
                    <WhatsappLink
                      phone={whatsapp}
                      name={name}
                      shown={formatInternationalPhone(whatsapp)}
                      label={`${formatInternationalPhone(whatsapp)}, escrever no WhatsApp`}
                      variant="link"
                      className="h-6 p-0 font-normal underline"
                      // Dragged, a link would leave as an address: this way the number is selected and copied.
                      draggable={false}
                    />
                  ) : (
                    missing
                  )}
                </TableCell>
                <TableCell className="hidden min-w-40 whitespace-normal wrap-anywhere xl:table-cell">{email ?? missing}</TableCell>
                <TableCell className="xl:min-w-46">
                  <div className="flex flex-wrap gap-1">
                    <ProfileBadges profiles={profiles} />
                  </div>
                </TableCell>
                <TableCell className="max-w-48">
                  <div className="flex flex-wrap gap-1">
                    <LabelBadges labels={labels} />
                  </div>
                </TableCell>
                <TableCell className="tabular-nums">
                  <time dateTime={first_contact_on}>{formatDay(first_contact_on)}</time>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Card>
      <ul className="space-y-3 md:hidden">
        {contacts.map(({ id, name, whatsapp, profiles, labels }) => (
          <li key={id}>
            <Card className="relative gap-2 p-4">
              <Link
                href={`/clientes/${id}`}
                className="font-semibold text-primary underline after:absolute after:inset-0 after:rounded-xl"
              >
                <span className="line-clamp-2 wrap-anywhere">{name}</span>
              </Link>
              {arrived && arrivedNow}
              {whatsapp && (
                <WhatsappLink
                  phone={whatsapp}
                  name={name}
                  shown={formatInternationalPhone(whatsapp)}
                  label={`${formatInternationalPhone(whatsapp)}, escrever no WhatsApp`}
                  variant="link"
                  // Beside the link of the card, and over the area that it covers.
                  className="relative h-auto min-h-11 max-w-full self-start px-0 font-normal whitespace-normal underline tabular-nums"
                />
              )}
              <ContactTags profiles={profiles} labels={labels} maxLabels={maxLabelsInCard} />
            </Card>
          </li>
        ))}
      </ul>
    </>
  );
}
