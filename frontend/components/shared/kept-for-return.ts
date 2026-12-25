// Next hides the page left behind with what was typed in it, and a form leaves the screen with the reading that it shows.
// So the readings that hold a form outlive the 5 minutes of the cache. They stay in it, where every cleaning reaches them.
export const keptForReturn = { gcTime: 60 * 60 * 1000 };
