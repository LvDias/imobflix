"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useRef, useState } from "react";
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
const isRefused = (error: unknown) => error instanceof ApiError && error.status === 409 && error.detail?.code === "refused";

export function AddressForm({ site, ...place }: FormPlace & { site: MySite }) {
  const { changeAddress } = useSiteWrites();
  const [version] = useState(site.version);
  const [free, setFree] = useState<string>();
  const last = useRef<string>(undefined);
  const form = useForm<z.input<typeof addressSchema>, unknown, z.output<typeof addressSchema>>({
    resolver: zodResolver(addressSchema),
    defaultValues: { address: site.address ?? site.suggested_address ?? "" },
  });
  const { errors } = form.formState;
  const field = form.register("address", { onChange: () => setFree(undefined) });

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
        if (!isRefused(error)) return false;
        form.setError("address", { message: free ? justTaken : taken }, { shouldFocus: true });
        setFree(undefined);
        return true;
      }}
    >
      <FormField
        label={`Endereço do site, depois de ${siteAddress("")}`}
        help="Letras sem acento, números e hífen. De 3 a 40 caracteres."
        error={errors.address?.message}
      >
        {(control) => (
          <Input
            {...control}
            {...field}
            onBlur={(event) => {
              void field.onBlur(event);
              void check();
            }}
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
          />
        )}
      </FormField>
      <p role="status" className="text-sm empty:sr-only">
        {free && "Este endereço está livre."}
      </p>
    </SettingForm>
  );
}
