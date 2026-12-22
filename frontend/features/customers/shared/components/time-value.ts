type TimeEvent = { currentTarget: HTMLInputElement };

export function timeInput(value: string, onChange: (time: string) => void) {
  const read = ({ currentTarget }: TimeEvent) =>
    onChange(currentTarget.validity.badInput ? "incomplete" : currentTarget.value);
  return { value: value === "incomplete" ? "" : value, onChange: read, onBlur: read };
}
