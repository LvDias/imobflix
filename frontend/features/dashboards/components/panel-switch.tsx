import { FormField } from "@/components/shared/form-field";
import { ViewLink } from "@/components/shared/view-link";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import type { Panel } from "../api/use-saved-panel";

/** A list on a phone, where ten names would push the cards away, and links in a line from the tablet. */
export function PanelSwitch({ panels, openId, onOpen }: { panels: Panel[]; openId: string; onOpen: (id: string) => void }) {
  return (
    <>
      <div className="md:hidden">
        <FormField label="Painel aberto">
          {(control) => (
            <NativeSelect {...control} value={openId} onChange={(event) => onOpen(event.target.value)}>
              {panels.map(({ id, name }) => (
                <NativeSelectOption key={id} value={id}>
                  {name}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          )}
        </FormField>
      </div>
      <nav aria-label="Meus painéis" className="border-b max-md:hidden">
        <ul className="flex flex-wrap gap-x-1">
          {panels.map(({ id, name }) => (
            <li key={id}>
              <ViewLink href={`/painel?${new URLSearchParams({ painel: id })}`} active={id === openId}>
                {name}
              </ViewLink>
            </li>
          ))}
        </ul>
      </nav>
    </>
  );
}
