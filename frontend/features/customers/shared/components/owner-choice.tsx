"use client";

import { useId } from "react";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { FieldProblem } from "@/components/shared/field-problem";
import type { components } from "@/lib/api/schema";
import { useLinkedOwners } from "../api/use-linked-owners";
import { LoadFailure } from "./load-failure";
import { LoadingRows } from "./loading-rows";

type Schemas = components["schemas"];

export function OwnerChoice({
  parties,
  propertyId,
  legend,
  value,
  onChange,
  error,
}: {
  parties: Pick<Schemas["DealPartyDto"], "contact_id">[];
  propertyId: string;
  legend: string;
  value: string[];
  onChange: (ids: string[]) => void;
  error?: string;
}) {
  const id = useId();
  const { data, isError, isFetching, refetch } = useLinkedOwners(propertyId);
  const inDeal = ({ contact_id }: Schemas["PropertyOwnerDto"]) => parties.some((party) => party.contact_id === contact_id);
  const owners = data?.filter(({ is_removed }) => !is_removed);
  if (!owners && isError) {
    return (
      <LoadFailure retrying={isFetching} onRetry={() => void refetch()}>
        Não foi possível carregar os proprietários.
      </LoadFailure>
    );
  }
  if (!owners) return <LoadingRows />;
  if (owners.length === 0) return null;
  const others = owners.filter((owner) => !inDeal(owner));
  return (
    <div role="group" aria-labelledby={id} className="space-y-2 text-sm">
      <p id={id} className="font-semibold">
        {legend}
      </p>
      {owners.filter(inDeal).map(({ contact_id, name }) => (
        <p key={contact_id} className="wrap-anywhere">
          {name} já participa
        </p>
      ))}
      {others.length > 0 && (
        <CheckboxList
          options={others.map(({ contact_id, name }) => ({ id: contact_id, label: name }))}
          value={value}
          onChange={onChange}
        />
      )}
      {error && <FieldProblem>{error}</FieldProblem>}
    </div>
  );
}
