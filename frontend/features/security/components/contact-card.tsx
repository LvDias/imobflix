"use client";

import { useRef, useState } from "react";
import { formatPhone } from "@/components/shared/phone-field";
import { useCurrentUser } from "@/lib/session";
import type { Channel } from "../api/use-security";
import { ContactChange } from "./contact-change";
import { EndAllSessions } from "./end-all-sessions";
import { OpenFormButton } from "./open-form-button";
import type { Forms } from "./security-page";
import { SecurityRow } from "./security-row";
import { useFormFocus } from "./use-form-focus";

const noticeTexts = {
  email: "Avisamos no seu e-mail anterior.",
  phone: "Enviamos um aviso para o seu e-mail.",
};

export function ContactCard({ forms }: { forms: Forms }) {
  const { data: user } = useCurrentUser();
  const [changed, setChanged] = useState<Channel | null>(null);
  const headingRef = useRef<HTMLHeadingElement>(null);
  if (!user) return null;
  return (
    <SecurityRow
      ref={headingRef}
      title="E-mail e celular"
      isHeld={forms.open === "email" || forms.open === "phone" || changed !== null}
    >
      <ContactRow
        channel="email"
        label="E-mail"
        value={user.email}
        forms={forms}
        onStart={() => setChanged(null)}
        onChanged={() => setChanged("email")}
      />
      <ContactRow
        channel="phone"
        label="Celular"
        value={formatPhone(user.phone)}
        forms={forms}
        onStart={() => setChanged(null)}
        onChanged={() => setChanged("phone")}
      />
      <p role="status" className="text-sm empty:sr-only">
        {changed && noticeTexts[changed]}
      </p>
      {changed && (
        <div className="space-y-2">
          <p className="text-sm text-muted-foreground">
            As sessões abertas em outros aparelhos continuam valendo. Se quiser, encerre todas.
          </p>
          <EndAllSessions locked={forms.locked} headingRef={headingRef} />
        </div>
      )}
    </SecurityRow>
  );
}

function ContactRow({
  channel,
  label,
  value,
  forms,
  onStart,
  onChanged,
}: {
  channel: Channel;
  label: string;
  value: string;
  forms: Forms;
  onStart: () => void;
  onChanged: () => void;
}) {
  const { triggerRef, close } = useFormFocus(forms);
  const open = forms.open === channel;
  return (
    <div className="space-y-4 border-t pt-4">
      <div className="flex flex-col gap-2 md:flex-row md:items-center md:justify-between">
        <dl className="min-w-0">
          <dt className="text-sm text-muted-foreground">{label}</dt>
          <dd className="wrap-anywhere">{value}</dd>
        </dl>
        {!open && (
          <OpenFormButton
            ref={triggerRef}
            forms={forms}
            form={channel}
            aria-label={`Alterar ${label.toLowerCase()}`}
            onOpen={onStart}
          >
            Alterar
          </OpenFormButton>
        )}
      </div>
      {open && (
        <ContactChange
          channel={channel}
          forms={forms}
          onCancel={close}
          onChanged={() => {
            onChanged();
            close();
          }}
        />
      )}
    </div>
  );
}
