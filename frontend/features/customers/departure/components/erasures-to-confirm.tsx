"use client";

import { useId, useRef, useState } from "react";
import { toast } from "sonner";
import { focusOnMount } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { FormSheet } from "@/components/shared/form-sheet";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { ConfirmItems } from "@/features/customers/shared/components/confirm-items";
import { formatDay } from "@/features/customers/shared/components/dates";
import { LoadFailure } from "@/features/customers/shared/components/load-failure";
import { useSheet } from "@/features/customers/shared/components/use-sheet";
import { useErasuresToConfirm, type ErasureToConfirm } from "../api/use-record";
import { FoldedSection } from "./folded-section";
import { Section } from "./held-deals";
import { titleRef } from "./title-ref";

const nameOf = ({ customer_name }: ErasureToConfirm) => customer_name ?? "um cliente";
const whenLeft = ({ broker_name, left_on }: ErasureToConfirm) =>
  `saiu com ${broker_name ?? "um corretor"} em ${formatDay(left_on)}`;

// Who left and has to be erased, but more would leave of the properties than was confirmed. In no other list.
export function ErasuresToConfirm() {
  const query = useErasuresToConfirm(true);
  const { sheet, show, landOn } = useSheet(titleRef);
  const [chosen, setChosen] = useState<ErasureToConfirm>();
  const headingRef = useRef<HTMLHeadingElement>(null);
  const rows = query.data?.data ?? [];
  const waiting = query.data?.waits_for_property_copy ?? [];
  const copies = waiting.length > 0 && <WaitingForCopy rows={waiting} />;
  if (rows.length === 0 && !query.isError && !sheet.open) return copies;
  return (
    <>
      <Section title="Esperam a sua conferência" ref={headingRef}>
        <p className="text-sm">
          Estes clientes pediram para apagar os dados. Depois do pedido, mudou a lista do que será apagado nos imóveis.
          Enquanto ninguém conferir, nada é apagado.
        </p>
        {query.isError && (
          <LoadFailure
            retrying={query.isFetching}
            onRetry={() => {
              headingRef.current?.focus();
              void query.refetch();
            }}
          >
            Não foi possível {query.data ? "atualizar" : "carregar"} o que espera a sua conferência.
          </LoadFailure>
        )}
        {rows.length > 0 && (
          <Card className="py-0">
            <ul className="divide-y px-4">
              {rows.map((one) => (
                <li key={`${one.departure_id} ${one.contact_id}`} className="space-y-3 py-4 text-sm wrap-anywhere">
                  <div className="space-y-1">
                    <Who erasure={one} />
                  </div>
                  <Button
                    className="h-11 w-full md:h-9 md:w-auto"
                    aria-label={`Conferir: ${nameOf(one)}, que ${whenLeft(one)}`}
                    onClick={({ currentTarget }) => {
                      setChosen(one);
                      show(currentTarget);
                    }}
                  >
                    Conferir
                  </Button>
                </li>
              ))}
            </ul>
          </Card>
        )}
        {chosen && (
          <FormSheet title="Conferir o que será apagado" startsAtTitle {...sheet}>
            <ConfirmForm
              key={chosen.contact_id}
              erasure={rows.find(({ contact_id }) => contact_id === chosen.contact_id) ?? chosen}
              isOver={query.isSuccess && !rows.some(({ contact_id }) => contact_id === chosen.contact_id)}
              onDone={() => {
                landOn(() => headingRef.current ?? titleRef.current);
                sheet.onOpenChange(false);
              }}
            />
          </FormSheet>
        )}
      </Section>
      {copies}
    </>
  );
}

// Asked for after the customer left. Nothing to do here, and never which property.
function WaitingForCopy({ rows }: { rows: ErasureToConfirm[] }) {
  const [isOpen, setOpen] = useState(false);
  const count = rows.length === 1 ? "1 cliente" : `${rows.length} clientes`;
  return (
    <FoldedSection
      title="Esperam a cópia de um imóvel"
      summary={`${count}. Você não precisa fazer nada.`}
      isOpen={isOpen}
      onToggle={setOpen}
    >
      <p className="text-sm">
        Um imóvel que saiu com um corretor ainda não foi copiado para ele. Os dados destes clientes são apagados depois
        disso. Pode demorar se o imóvel tiver uma locação em vigor. Você não precisa fazer nada.
      </p>
      <Card className="py-0">
        <ul className="divide-y px-4">
          {rows.map((one) => (
            <li key={`${one.departure_id} ${one.contact_id}`} className="space-y-1 py-4 text-sm wrap-anywhere">
              <Who erasure={one} />
            </li>
          ))}
        </ul>
      </Card>
    </FoldedSection>
  );
}

const Who = ({ erasure }: { erasure: ErasureToConfirm }) => (
  <>
    <h3 className="font-semibold">Apagar os dados de {nameOf(erasure)}</h3>
    <p className="first-letter:uppercase">{whenLeft(erasure)}.</p>
    {!erasure.customer_name && <p>O cadastro dele já foi apagado, porque o prazo acabou.</p>}
  </>
);

function ConfirmForm({ erasure, isOver, onDone }: { erasure: ErasureToConfirm; isOver: boolean; onDone: () => void }) {
  const { contact_id, broker_name, customer_name } = erasure;
  const formId = useId();
  return (
    <ConfirmItems
      contactId={contact_id}
      intro={`Pedido para apagar os dados de ${nameOf(erasure)}, que ${whenLeft(erasure)}. Desde a última confirmação, mudou a lista do que será apagado nos imóveis.`}
      effect={
        <>
          {customer_name
            ? "Ao confirmar, a cópia que ficou na imobiliária é apagada em seguida, menos os dados que ficam guardados por causa de um negócio fechado."
            : "O cadastro deste cliente já foi apagado, porque o prazo acabou. Ao confirmar, os dados dele são apagados também nos imóveis e nas autorizações para anunciar. O imóvel que é só dele perde os dados, as fotos e os arquivos."}{" "}
          Os dados que foram com {broker_name ?? "o corretor"} não mudam.{" "}
          <strong className="font-semibold">Não dá para desfazer.</strong>
        </>
      }
      erasesNow
      unconfirmed="Não deu para confirmar se a conferência foi registrada. Confira na lista antes de tentar de novo."
      isOver={isOver}
      over={
        <div ref={focusOnMount} tabIndex={-1}>
          <FormAlert>Este cliente não espera mais a sua conferência.</FormAlert>
        </div>
      }
      formId={formId}
      onConfirmed={() => {
        toast.success("Confirmado. Os dados são apagados em seguida.");
        // An answer that is late must not close the sheet of another customer.
        if (document.getElementById(formId)) onDone();
      }}
    />
  );
}
