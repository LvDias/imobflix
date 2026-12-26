"use client";

import { useContext } from "react";
import Link from "next/link";
import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { WalletCards } from "lucide-react";
import { Controller, useForm, useWatch } from "react-hook-form";
import type { z } from "zod";
import { EmptyState } from "@/components/shared/empty-state";
import { FormAlert } from "@/components/shared/form-alert";
import { SaveFailure, showFieldFailure } from "@/components/shared/save-failure";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/client";
import { booksKey, type Book } from "../../shared/api/use-books";
import type { Account } from "../../shared/api/use-catalog";
import { ReportLostBook } from "../../shared/components/finance-block";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { optionsOf, SelectField } from "../../shared/components/select-field";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { useUpload } from "../api/use-upload";
import { fileSchema } from "../schemas/import";
import { FileField } from "./file-field";
import { StepHeading } from "./step-heading";
import { UploadButton } from "./upload-button";
import type { ImportFlow } from "./use-import-flow";

type Props = { book: Book; accounts: Account[]; flow: ImportFlow; headingRef: HeadingRef };

export function useLostBook() {
  const client = useQueryClient();
  const report = useContext(ReportLostBook);
  return (failure: unknown) => {
    if (!(failure instanceof ApiError) || failure.status !== 404) return false;
    void client.invalidateQueries({ queryKey: booksKey });
    report?.();
    return true;
  };
}

export function FileStep(props: Props) {
  const { href } = useFinanceAddress();
  if (props.accounts.length > 0) return <FileForm {...props} />;
  return (
    <>
      {props.flow.notice && <FormAlert>{props.flow.notice}</FormAlert>}
      <EmptyState
        icon={WalletCards}
        title="Cadastre uma conta bancária para importar"
        description="As linhas do extrato entram na conta que você escolher."
        action={
          <Button asChild className="h-11 md:h-9">
            <Link href={href("/financeiro/ajustes", { secao: "contas" })}>Cadastrar conta bancária</Link>
          </Button>
        }
      />
    </>
  );
}

function FileForm({ book, accounts, flow, headingRef }: Props) {
  const { href } = useFinanceAddress();
  const lostBook = useLostBook();
  const upload = useUpload(book.id);
  const { sent } = flow;
  const form = useForm<z.input<typeof fileSchema>, unknown, z.output<typeof fileSchema>>({
    resolver: zodResolver(fileSchema),
    defaultValues: {
      account: accounts.find(({ id }) => id === sent?.account)?.id ?? (accounts.length === 1 ? accounts[0].id : ""),
      file: sent?.file ?? null,
    },
  });
  const file = useWatch({ control: form.control, name: "file" });

  const submit = async (values: z.output<typeof fileSchema>) => {
    if (flow.reopen(values.file, values.account)) return;
    try {
      const answer = await upload.send(values);
      if (answer?.import) flow.openSaved(answer.import, { sent: values });
      else if (answer?.columns) flow.openColumns({ ...values, table: answer.columns });
    } catch (failure) {
      if (!lostBook(failure) && showFieldFailure(form, failure)) upload.reset();
    }
  };

  return (
    <form
      noValidate
      method="post"
      aria-busy={upload.pending}
      className="max-w-xl space-y-6"
      onSubmit={(event) => void form.handleSubmit(submit)(event)}
    >
      {flow.notice && <FormAlert>{flow.notice}</FormAlert>}
      <StepHeading name="Arquivo" steps={/\.ofx$/i.test(file?.name ?? "") ? 3 : 4} headingRef={headingRef}>
        Escolha o extrato
      </StepHeading>
      {upload.error && <SaveFailure error={upload.error} unconfirmed={false} />}
      <fieldset disabled={upload.pending} className="min-w-0">
        <SelectField
          form={form}
          name="account"
          label="Conta bancária"
          options={optionsOf(accounts)}
          help={
            <>
              Para fatura de cartão, lance as compras em <Link href={href("/financeiro/lancamentos")}>Lançamentos</Link>.
            </>
          }
        />
      </fieldset>
      <Controller
        control={form.control}
        name="file"
        render={({ field, fieldState }) => (
          <FileField
            label="Arquivo do extrato"
            help="OFX ou CSV, até 5 MB e 5.000 linhas. Baixe no site ou no aplicativo do seu banco."
            file={field.value}
            error={fieldState.error?.message}
            progress={upload.pending && upload.progress < 1 ? upload.progress : undefined}
            buttonRef={field.ref}
            onChange={(chosen) => {
              upload.cancel();
              form.clearErrors("file");
              field.onChange(chosen);
            }}
          />
        )}
      />
      <UploadButton pending={upload.pending} />
    </form>
  );
}
