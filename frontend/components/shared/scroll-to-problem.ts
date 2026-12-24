// For what was sent while the person may be doing something else: the focus stays where it is, and the page only
// moves when the person is still at the button that sent it. Safari may leave the focus of a click on the body.
export function scrollToProblem(button: HTMLElement | null, problem: HTMLElement | null) {
  if (!button || ![button, document.body].includes(document.activeElement as HTMLElement)) return;
  const { top, bottom } = button.getBoundingClientRect();
  if (bottom > 0 && top < window.innerHeight) problem?.scrollIntoView({ block: "nearest" });
}
