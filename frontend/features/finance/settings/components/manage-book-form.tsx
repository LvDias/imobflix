"use client";

import { useState } from "react";
import Link from "next/link";
import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Controller, useForm, useWatch } from "react-hook-form";
import { useScope } from "@/components/shared/area-watch";
import { CheckboxList } from "@/components/shared/checkbox-list";
import { FieldProblem } from "@/components/shared/field-problem";
import { roleLabels } from "@/components/shared/role-labels";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { booksKey, type Book } from "../../shared/api/use-books";
import { FinanceBlock } from "../../shared/components/finance-block";
import { RecordForm } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { removeBook, saveBook, useFinanceMembers } from "../api/books";
import { bookSchema } from "../schemas/settings";
import { RowsSkeleton } from "../../shared/components/rows";
import { TextField } from "../../shared/components/text-field";

type FinanceMember = NonNullable<ReturnType<typeof useFinanceMembers>["data"]>[number];
type Props = { book: Book; headingRef: HeadingRef; onRemoved: () => void; onClose: () => void };

export function ManageBookForm(props: Props) {
  useScope("members");
  return (
    <FinanceBlock
      query={useFinanceMembers()}
      errorText="Não foi possível carregar quem tem acesso."
      skeleton={<RowsSkeleton />}
    >
      {(members) => <Fields {...props} members={members} />}
    </FinanceBlock>
  );
}

function Fields({ book, members, headingRef, onRemoved, onClose }: Props & { members: FinanceMember[] }) {
  const client = useQueryClient();
  const [opened] = useState(book);
  const form = useForm({
    resolver: zodResolver(bookSchema),
    defaultValues: { name: opened.name, member_ids: opened.member_ids ?? [] },
  });
  const chosen = useWatch({ control: form.control, name: "member_ids" });
  const stillThere = (ids: string[]) => ids.filter((id) => members.some((member) => member.id === id));
  return (
    <RecordForm
      form={form}
      onSave={({ name, member_ids }) => saveBook(opened, { name, member_ids: stillThere(member_ids) })}
      done="Livro atualizado."
      removal={{
        label: "Excluir livro",
        title: `Excluir ${opened.name}?`,
        description: "O livro sai da lista para todos, e não dá para desfazer. Só um livro vazio pode ser excluído.",
        confirmLabel: "Excluir livro",
        done: "Livro excluído.",
        run: async () => {
          await removeBook(opened.id);
          // Until the list is read again, a page that looks for its first book must not find this one.
          client.setQueryData<Book[]>(booksKey, (books) => books?.filter(({ id }) => id !== opened.id));
          onRemoved();
        },
      }}
      headingRef={headingRef}
      onClose={onClose}
    >
      <TextField form={form} name="name" label="Nome do livro" />
      <FieldSet className="gap-2">
        <FieldLegend variant="label" className="mb-1">
          Quem pode ver e lançar neste livro
        </FieldLegend>
        <p className="text-sm text-muted-foreground">
          Quem tem acesso pode ler, criar, alterar e excluir lançamentos.
        </p>
        <p className="flex min-h-11 items-center text-sm">Você (sempre tem acesso)</p>
        <Controller
          control={form.control}
          name="member_ids"
          render={({ field: { value, onChange }, fieldState: { error } }) => (
            <>
              <CheckboxList
                options={members.map(({ id, name, role }) => ({
                  id,
                  label: role ? `${name} · ${roleLabels[role]}` : name,
                }))}
                value={value}
                onChange={onChange}
              />
              {error && <FieldProblem>{error.message}</FieldProblem>}
            </>
          )}
        />
        <p role="status" className="text-sm font-semibold empty:sr-only">
          {opened.kind === "personal" &&
            stillThere(chosen).length > 0 &&
            "Este é um livro pessoal. A pessoa verá seus gastos, dívidas e patrimônio."}
        </p>
        <p className="text-sm text-muted-foreground">
          Não encontrou alguém? Libere o financeiro em{" "}
          <Link href="/configuracoes/membros" className="text-primary underline underline-offset-4">
            Membros
          </Link>
          .
        </p>
      </FieldSet>
    </RecordForm>
  );
}
