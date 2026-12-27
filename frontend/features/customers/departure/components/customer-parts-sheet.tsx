"use client";

import { ErrorState } from "@/components/shared/error-state";
import { FormSheet } from "@/components/shared/form-sheet";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { formatDay } from "@/features/customers/shared/components/dates";
import { documentKindLabels } from "@/features/customers/shared/components/document-upload";
import { LoadingRows } from "@/features/customers/shared/components/loading-rows";
import type { SheetControl } from "@/features/customers/shared/components/use-sheet";
import { useCurrentUser } from "@/lib/session";
import { useCustomerParts, type CustomerParts, type DepartingCustomer } from "../api/use-departure";
import { agencyCopyText, keptForLonger, mayBeMore } from "./departure-texts";

type Going = CustomerParts["goes"][number];
type Staying = CustomerParts["stays"][number];

const fields: Record<NonNullable<Going["field"]>, string> = {
  name: "Nome",
  whatsapp: "WhatsApp",
  email: "E-mail",
  document: "CPF ou CNPJ",
  rg: "RG e órgão emissor",
  address: "Endereço",
  birth_date: "Nascimento",
  marital_status: "Estado civil",
  profession: "Profissão",
};
const reasons: Record<Staying["reason"], string> = {
  recorded_by_the_agency: "Preenchido pela imobiliária",
  closed_deal: "Faz parte de um negócio fechado",
  contract: "Contrato",
  names_someone_else: "O arquivo é de um negócio com outra pessoa, que não é sua cliente.",
};

// Never a value: only names of fields and files.
function PartName({ part: { field, document } }: { part: Going | Staying }) {
  if (field) return fields[field];
  return document && `${document.name} (${documentKindLabels[document.kind]})`;
}

function Changed({ part: { changed_on, is_my_value } }: { part: Going }) {
  if (!changed_on) return null;
  return (
    <p className="text-muted-foreground">
      A imobiliária alterou em {formatDay(changed_on)}. Vai o valor {is_my_value ? "que você tinha registrado" : "atual"}.
    </p>
  );
}

export function CustomerPartsSheet({ customer, sheet }: { customer: DepartingCustomer; sheet: SheetControl["sheet"] }) {
  return (
    <FormSheet title="O que vai e o que fica" description={customer.name} startsAtTitle readOnly {...sheet}>
      <Parts id={customer.id} />
    </FormSheet>
  );
}

function Parts({ id }: { id: string }) {
  const query = useCustomerParts(id);
  const { data: user } = useCurrentUser();
  if (!query.data) {
    if (!query.isError) return <LoadingRows rows={6} />;
    return (
      <ErrorState
        description="Não foi possível carregar o que vai e o que fica."
        retrying={query.isFetching}
        onRetry={() => void query.refetch()}
      />
    );
  }
  const { goes, stays, has_mixed_deal, agency_copy_days, has_referrals } = query.data;
  const byFieldsFirst = (a: Going | Staying, b: Going | Staying) => Number(!a.field) - Number(!b.field);
  return (
    <div className="space-y-6 text-sm wrap-anywhere">
      <section aria-labelledby={`vai-${id}`} className="space-y-2">
        <h3 id={`vai-${id}`} className="text-base font-semibold">
          Vai com você
        </h3>
        <ul className="list-disc space-y-2 pl-5">
          <li>Nome, WhatsApp, e-mail e o histórico que você registrou</li>
          {goes.toSorted(byFieldsFirst).map((part) => (
            <li key={part.field ?? part.document?.id}>
              <PartName part={part} />
              <Changed part={part} />
            </li>
          ))}
        </ul>
        <p>Do que outras pessoas escreveram no histórico, vão só o tipo e a data.</p>
      </section>
      <section aria-labelledby={`fica-${id}`} className="space-y-2">
        <h3 id={`fica-${id}`} className="text-base font-semibold">
          Fica na imobiliária
        </h3>
        {agency_copy_days != null && (
          <p>
            {agencyCopyText(agency_copy_days)}
            {user?.properties_enabled && ` ${keptForLonger}`}
          </p>
        )}
        <ul className="list-disc space-y-2 pl-5">
          {stays.toSorted(byFieldsFirst).map((part) => (
            <li key={part.field ?? part.document?.id}>
              <PartName part={part} />
              <p className="text-muted-foreground">{reasons[part.reason]}</p>
            </li>
          ))}
          <li>Anotações do cadastro e textos dos negócios, como descrição e checklist.</li>
          {has_referrals && (
            <li>Quem indicou o cliente, com a observação e o motivo de não valer, a não ser que só você tenha registrado e que essa pessoa também vá.</li>
          )}
        </ul>
        <p>{mayBeMore}</p>
      </section>
      {has_mixed_deal && (
        <Alert role="note">
          <AlertDescription className="text-foreground">
            Neste negócio há outra pessoa que não é sua cliente. Os textos dele não vão. Os seus documentos podem citar
            essa pessoa: confira antes de usar.
          </AlertDescription>
        </Alert>
      )}
    </div>
  );
}
