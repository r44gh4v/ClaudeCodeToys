/**
 * Classes for a `Row` in a narrow window, as at 200% zoom: the state and the
 * control go under the words, at their edge, and the arrow stays beside the title.
 */
export const stackedRow = [
  "max-[44rem]:[&_[data-row-text]]:basis-full",
  "max-[44rem]:[&_[data-row-control]]:ml-0",
  "max-[44rem]:[&_[data-row-control]]:max-w-full",
  "max-[44rem]:[&_[data-row-control]]:justify-start",
  "max-[44rem]:[&_[data-row-end]]:self-start",
].join(" ");
