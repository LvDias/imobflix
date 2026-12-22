export function TestLink({
  onNavigate,
  prefetch,
  ...props
}: React.ComponentProps<"a"> & { prefetch?: boolean; onNavigate?: (event: Event) => void }) {
  void prefetch;
  return (
    <a
      {...props}
      onClick={(event) => {
        if (event.defaultPrevented) return;
        event.preventDefault();
        onNavigate?.(event.nativeEvent);
      }}
    />
  );
}
