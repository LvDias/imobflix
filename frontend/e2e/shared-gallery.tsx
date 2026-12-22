"use client";

import { useRef, useState } from "react";
import { businessDate, invalidDate, isValidDate } from "@/components/shared/business-date";
import { DateField } from "@/components/shared/date-field";
import { FormField } from "@/components/shared/form-field";
import { FormSheet, FormSheetFooter } from "@/components/shared/form-sheet";
import { HomeBlock } from "@/components/shared/home-block";
import { invalidWhatsapp, isValidInternationalPhone } from "@/components/shared/international-phone";
import { InternationalPhoneField } from "@/components/shared/international-phone-field";
import { invalidMoney, parseMoney } from "@/components/shared/money";
import { MoneyField } from "@/components/shared/money-field";
import { Button } from "@/components/ui/button";

export function SharedGallery() {
  const [open, setOpen] = useState(false);
  return (
    <section className="space-y-4">
      <h2 className="text-base font-semibold">Clientes</h2>
      <FormSheet
        trigger={
          <Button variant="outline" className="h-11">
            Abrir formulário
          </Button>
        }
        title="Novo negócio"
        open={open}
        onOpenChange={setOpen}
      >
        <DealForm />
      </FormSheet>
      <Block title="Para hoje" count={1} />
      <Block title="Aniversários de hoje" count={0} />
      <Block title="Negócios parados" failed />
    </section>
  );
}

function DealForm() {
  const [phone, setPhone] = useState("");
  const [amount, setAmount] = useState("");
  const [date, setDate] = useState(businessDate);
  const [checked, setChecked] = useState(false);
  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        setChecked(true);
      }}
    >
      <InternationalPhoneField
        value={phone}
        onChange={setPhone}
        error={checked && !isValidInternationalPhone(phone) ? invalidWhatsapp : undefined}
      />
      <FormField label="Valor em reais" error={checked && parseMoney(amount) === undefined && invalidMoney}>
        {(control) => (
          <MoneyField {...control} value={amount} onChange={(event) => setAmount(event.target.value)} />
        )}
      </FormField>
      <DateField
        label="Data"
        shortcuts
        time={{ label: "Horário (opcional)", help: "Sem horário, só fica atrasado no dia seguinte." }}
        value={date}
        onChange={setDate}
        error={checked && !isValidDate(date) ? invalidDate : undefined}
      />
      <FormSheetFooter dirty={phone !== "" || amount !== ""} pending={false} />
    </form>
  );
}

function Block({ title, count, failed = false }: { title: string; count?: number; failed?: boolean }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  return (
    <HomeBlock
      title={title}
      count={count}
      empty="Ninguém faz aniversário hoje."
      query={{ isLoadingError: failed, refetch: () => new Promise(() => {}) }}
      headingRef={headingRef}
    >
      <p className="text-sm">Ligar para Bia Exemplo</p>
    </HomeBlock>
  );
}
