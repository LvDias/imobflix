// For a test that has a list of files: nothing is ever seen, so no line asks for its preview.
window.IntersectionObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as unknown as typeof IntersectionObserver;
