import { Money } from "@/components/shared/money-text";
import type { Property, PropertySummary } from "../api/use-properties";
import { hasRent, hasSale } from "../options";

type Priced = Pick<PropertySummary, "purpose" | "sale_price_cents" | "rent_cents" | "monthly_total_cents">;
type Charged = Pick<Property, "condominium_fee_cents" | "property_tax_cents" | "property_tax_period">;

const isFilled = (cents: number | null | undefined) => typeof cents === "number";

function chargesIn(charges: Charged | undefined) {
  if (!charges) return "encargos";
  const fee = isFilled(charges.condominium_fee_cents) && "condomínio";
  const tax = isFilled(charges.property_tax_cents) && "IPTU";
  return [fee, tax].filter(Boolean).join(" e ");
}

function Charges({ charges }: { charges: Charged }) {
  const { condominium_fee_cents: fee, property_tax_cents: tax, property_tax_period } = charges;
  if (!isFilled(fee) && !isFilled(tax)) return null;
  return (
    <p className="text-sm text-muted-foreground">
      {isFilled(fee) && (
        <span className="inline-block">
          Condomínio <Money cents={Number(fee)} /> por mês
        </span>
      )}
      {isFilled(fee) && isFilled(tax) && " · "}
      {isFilled(tax) && (
        <span className="inline-block">
          IPTU <Money cents={Number(tax)} /> {property_tax_period === "yearly" ? "por ano" : "por mês"}
        </span>
      )}
    </p>
  );
}

// `charges` only in the record: the list has no more than their total.
export function PriceText({ property, charges }: { property: Priced; charges?: Charged }) {
  const { purpose, sale_price_cents: sale, rent_cents: rent, monthly_total_cents: total } = property;
  const both = purpose === "sale_and_rent";
  const showsSale = hasSale(purpose) && isFilled(sale);
  const showsRent = hasRent(purpose) && isFilled(rent);
  return (
    <div className="space-y-1">
      {!showsSale && !showsRent && <p className="text-muted-foreground">Preço não informado</p>}
      {showsSale && (
        <p>
          {both && <span className="text-sm text-muted-foreground">Venda </span>}
          <Money cents={Number(sale)} />
        </p>
      )}
      {hasSale(purpose) && charges && <Charges charges={charges} />}
      {showsRent && (
        <p>
          {both && <span className="text-sm text-muted-foreground">Locação </span>}
          <span className="inline-block">
            <Money cents={Number(rent)} /> por mês
          </span>
        </p>
      )}
      {showsRent && isFilled(total) && total !== rent && (
        <p className="text-sm text-muted-foreground">
          <Money cents={Number(total)} /> por mês com {chargesIn(charges)}
        </p>
      )}
    </div>
  );
}
