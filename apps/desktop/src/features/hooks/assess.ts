/** The most texts the backend assesses in one request. */
export const ASSESS_LIMIT = 500;

/** Assesses any number of texts, in as many requests as that takes. */
export async function assessInBatches<T>(texts: readonly string[], assess: (batch: string[]) => Promise<T[]>): Promise<T[]> {
  const batches: string[][] = [];
  for (let start = 0; start < texts.length; start += ASSESS_LIMIT) batches.push(texts.slice(start, start + ASSESS_LIMIT));
  return (await Promise.all(batches.map(assess))).flat();
}
