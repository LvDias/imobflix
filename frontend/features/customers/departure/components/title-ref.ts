// Where the focus goes when what had it is gone.
export const titleRef = {
  get current() {
    return document.querySelector("h1");
  },
};
