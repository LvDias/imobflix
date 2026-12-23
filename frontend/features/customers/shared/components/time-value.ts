type TimeEvent = { currentTarget: HTMLInputElement };

export function timeInput(value: string, onChange: (time: string) => void) {
  const read = ({ currentTarget }: TimeEvent) => {
    const typed = currentTarget.validity.badInput ? "incomplete" : currentTarget.value;
    if (typed !== value) onChange(typed);
  };
  return { value: value === "incomplete" ? "" : value, onChange: read, onKeyUp: read, onBlur: read };
}
