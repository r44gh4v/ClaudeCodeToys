export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Waits for `check` to return something other than a falsy value or an error. */
export async function until(check, what, timeout = 15_000) {
  const end = Date.now() + timeout;
  let last;
  for (;;) {
    try {
      const value = await check();
      if (value) return value;
      last = undefined;
    } catch (error) {
      last = error;
    }
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}${last ? `: ${last.message}` : ""}`);
    await sleep(100);
  }
}
