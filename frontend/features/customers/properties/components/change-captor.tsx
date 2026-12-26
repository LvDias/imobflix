"use client";

import { Controller, useForm } from "react-hook-form";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { MemberPicker } from "@/features/customers/shared/components/member-picker";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { useCurrentUser } from "@/lib/session";
import { useCaptorChange, type Property } from "../api/use-property";
import { useOpenSideRequest } from "../api/use-side-requests";
import { PropertyForm, PropertySheet, type PropertyFormProps } from "./property-form";

// Under what "Captação" says, for who manages the agency.
export function ChangeCaptor({
  property,
  headingRef,
}: {
  property: Property;
  headingRef: React.RefObject<HTMLHeadingElement | null>;
}) {
  const changing = useSheet(headingRef);
  const { readAgain } = useCaptorChange(property.id);
  const canManage = useCurrentUser().data?.workspace?.permissions.includes("property:manage");
  const { listing } = property;
  if (!listing || !canManage) return null;
  if (listing.belongs_to === "captor") {
    return (
      <p className="text-sm text-muted-foreground">
        Para trocar o captador, o imóvel precisa passar antes para a imobiliária.
      </p>
    );
  }
  if (!listing.can_change_captor) return null;
  const action = listing.captor ? "Trocar captador" : "Escolher captador";
  return (
    <>
      <Button variant="outline" className="h-11 w-fit md:h-9" onClick={(event) => changing.show(event.currentTarget)}>
        {action}
      </Button>
      <PropertySheet title={action} data={property} reload={readAgain} control={changing}>
        {(props) => <CaptorForm {...props} />}
      </PropertySheet>
    </>
  );
}

function CaptorForm({ start: { id, listing, version }, ...props }: PropertyFormProps<Property>) {
  const { change } = useCaptorChange(id);
  const { data: request } = useOpenSideRequest(id, true);
  const form = useForm({ defaultValues: { member_id: "" } });
  return (
    <PropertyForm
      {...props}
      form={form}
      recordId={id}
      notice="Captador alterado."
      before={async () => true}
      save={async ({ member_id }) => {
        const saved = await change(version, member_id);
        if (saved.version !== version) return;
        // The listing has only the name of the captor, so the choice may be the same person.
        toast.info("Esta pessoa já é o captador deste imóvel.");
        props.onSaved();
        return false;
      }}
    >
      <Controller
        control={form.control}
        name="member_id"
        rules={{ required: "Escolha o novo captador." }}
        render={({ field: { onChange, ref, value }, fieldState }) => (
          <MemberPicker
            ref={ref}
            legend="Novo captador"
            canBe={({ role }) => role === "owner" || role === "admin" || role === "broker"}
            value={value}
            onChange={onChange}
            error={fieldState.error?.message}
          />
        )}
      />
      <p className="text-sm wrap-anywhere">
        O novo captador passa a ver o proprietário e o endereço.
        {listing?.captor && !listing.is_captor && ` ${listing.captor.name} deixa de ver, se não for titular ou administrador.`}
      </p>
      {request && <p className="text-sm">O pedido aberto para mudar de quem é o imóvel é cancelado.</p>}
    </PropertyForm>
  );
}
