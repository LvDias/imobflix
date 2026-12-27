"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useRef, useState } from "react";
import { useForm } from "react-hook-form";
import type { z } from "zod";
import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/client";
import { checkAddress, useSiteWrites, type MySite } from "../api/use-my-site";
import { addressSchema } from "../schemas/site";
import { SettingForm, type FormPlace } from "./setting-form";
import { siteAddress } from "./site-address";

const taken = "Este endereço não está disponível. Tente outro.";
const justTaken = "Este endereço acabou de ser escolhido por outra pessoa. Tente outro.";
// Refused for the address, or for the limit of changes: the server says which.
const refusalOf = (error: unknown) =>
  error instanceof ApiError && error.status === 409 && error.detail?.code === "refused" ? error.detail.message : undefined;

export function AddressForm({ site, ...place }: FormPlace & { site: MySite }) {
  const { changeAddress } = useSiteWrites();
  const [version] = useState(site.version);
  // Also in the first time, on the way back: another address there is already one of the 5 changes.
  const [isChange] = useState(Boolean(site.address));
  const [free, setFree] = useState<string>();
  const last = useRef<string>(undefined);
  const form = useForm<z.input<typeof addressSchema>, unknown, z.output<typeof addressSchema>>({
    resolver: zodResolver(addressSchema),
    defaultValues: { address: site.address ?? site.suggested_address ?? "" },
  });
  const { errors } = form.formState;
  const ruleId = useId();
  const field = form.register("address", {
    // What was said was about another address.
    onChange: () => {
      setFree(undefined);
      form.clearErrors("address");
    },
  });

  // Never at each letter. When it does not answer, saving says it.
  async function check() {
    const { data } = addressSchema.safeParse(form.getValues());
    if (!data) return void form.trigger("address");
    if (data.address === site.address) return;
    last.current = data.address;
    const isFree = await checkAddress(data.address).catch(() => undefined);
    if (last.current !== data.address || addressSchema.safeParse(form.getValues()).data?.address !== data.address) return;
    if (isFree) setFree(data.address);
    if (isFree === false) form.setError("address", { message: taken });
  }

  return (
    <SettingForm
      {...place}
      form={form}
      isSaved={Boolean(site.address)}
      save={({ address }) => changeAddress({ address, version })}
      isHandled={(error) => {
        const refusal = refusalOf(error);
        if (!refusal) return false;
        form.setError("address", { message: refusal === taken && free ? justTaken : refusal }, { shouldFocus: true });
        setFree(undefined);
        return true;
      }}
    >
      {isChange && <p className="text-sm">O endereço antigo vai levar ao novo. Você pode mudar até 5 vezes por ano.</p>}
      {/* The answer comes when the field is left: its two lines are there before it, and nothing else moves. */}
      <div className="space-y-2">
        <FormField
          label={`Endereço do site, depois de ${siteAddress("")}`}
          error={errors.address && <span className="block min-h-10">{errors.address.message}</span>}
        >
          {(control) => (
            <>
              <Input
                {...control}
                {...field}
                aria-describedby={[control["aria-describedby"], ruleId].filter(Boolean).join(" ")}
                onBlur={(event) => {
                  void field.onBlur(event);
                  void check();
                }}
                autoComplete="off"
                autoCapitalize="none"
                spellCheck={false}
              />
              <p id={ruleId} className="text-sm text-muted-foreground">
                Letras sem acento, números e hífen. De 3 a 40 caracteres.
              </p>
            </>
          )}
        </FormField>
        {!errors.address && (
          <p role="status" className="min-h-10 text-sm">
            {free && "Este endereço está livre."}
          </p>
        )}
      </div>
    </SettingForm>
  );
}
