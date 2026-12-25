import { Copy } from "lucide-react";
import Link from "next/link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import type { Property } from "../../shared/api/use-properties";

// Only the owner and the admins of an agency get it: who registered the property was told nothing.
export function RepeatedNotice({ others }: { others: NonNullable<Property["may_be_repeated_of"]> }) {
  return (
    <Alert role="note">
      <Copy aria-hidden />
      <AlertDescription className="space-y-2 text-foreground">
        <p>
          <strong className="font-semibold">Pode ser repetido.</strong> O endereço inteiro ou a matrícula é igual em:
        </p>
        <ul className="space-y-2">
          {others.map(({ code, district, id, title }) => (
            <li key={id} className="wrap-anywhere">
              <Link href={`/imoveis/${id}`} className="text-primary underline">
                {code}: {title}
              </Link>
              , {district}
            </li>
          ))}
        </ul>
      </AlertDescription>
    </Alert>
  );
}
