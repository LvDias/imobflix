import Link from "next/link";
import { formatInternationalPhone } from "@/components/shared/international-phone";

type Person = {
  contact_id?: string | null;
  reference?: string | null;
  name: string;
  whatsapp?: string | null;
  is_removed: boolean;
};

// Who the reader does not see comes with a reference in place of the id. It is only for sending back: it opens nothing.
export const personId = ({ contact_id, reference }: Pick<Person, "contact_id" | "reference">) =>
  contact_id ?? reference ?? "";

export function PersonName({ person: { contact_id, is_removed, name, whatsapp } }: { person: Person }) {
  if (is_removed) return `${name} (cliente removido)`;
  if (!contact_id) return whatsapp ? `${name}, ${formatInternationalPhone(whatsapp)}` : name;
  return (
    <Link href={`/clientes/${contact_id}`} className="text-primary underline">
      {name}
    </Link>
  );
}
