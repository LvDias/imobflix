import { useId } from "react";
import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";
import { useDevelopers } from "../api/use-developments";

export function DeveloperField({ error, ...props }: React.ComponentProps<typeof Input> & { error?: string }) {
  const listId = useId();
  const { data: developers = [] } = useDevelopers();
  return (
    <FormField
      label="Construtora"
      help="Só o nome da empresa. O contato de quem trabalha lá fica em Clientes."
      error={error}
    >
      {(control) => (
        <>
          <Input {...control} {...props} autoComplete="off" list={listId} />
          <datalist id={listId}>
            {developers.map(({ id, name }) => (
              <option key={id} value={name} />
            ))}
          </datalist>
        </>
      )}
    </FormField>
  );
}
