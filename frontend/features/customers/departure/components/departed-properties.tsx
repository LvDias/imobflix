import type { DepartedProperty } from "../api/use-record";

// Only the code, always: a title that disappears would tell who left that the agency erased the data.
export function DepartedProperties({ properties, left }: { properties: DepartedProperty[]; left: string }) {
  return (
    <ul className="list-disc space-y-1 pl-5 text-sm">
      {properties.map(({ code, has_left }) => (
        <li key={code}>
          {code}: {has_left ? left : "espera um negócio retido terminar"}
        </li>
      ))}
    </ul>
  );
}
