import type { Removal } from "../../shared/components/record-form";

export function removalOf(record: {
  name: string;
  used: boolean;
  feminine?: boolean;
  done: string;
  run: () => Promise<unknown>;
}): Removal {
  const { name, used, feminine, done, run } = record;
  return {
    label: "Excluir",
    title: `Excluir ${name}?`,
    description: used
      ? `Os lançamentos antigos continuam com ${name}, que não aparece mais para novos lançamentos.`
      : `${feminine ? "Ela" : "Ele"} sai das listas.`,
    confirmLabel: "Excluir",
    done,
    run,
  };
}
