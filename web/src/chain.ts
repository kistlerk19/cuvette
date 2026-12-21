export const WIDTH = 640;
export const HEIGHT = 48;

/** What the first record of every ledger links back to. Drawn, it is a row of dots. */
export const GENESIS = "0".repeat(64);

/**
 * A real hash chain, built like the custody ledger: each link covers the one before it.
 * Altering one record changes its hash and every hash after it.
 */
export async function chain(length: number, altered = -1): Promise<string[]> {
  const links: string[] = [];
  let previous = new Uint8Array(32);
  for (let seq = 0; seq < length; seq++) {
    const body = new TextEncoder().encode(`vette.custody.v1\n${seq === altered ? "altered" : seq}`);
    const input = new Uint8Array([...previous, ...body]);
    previous = new Uint8Array(await crypto.subtle.digest("SHA-256", input));
    links.push(Array.from(previous, (byte) => byte.toString(16).padStart(2, "0")).join(""));
  }
  return links;
}

/**
 * One bar per hex digit, taller for higher digits. Every fingerprint has the same
 * number of bars, so the browser can morph one into another.
 */
export function bars(hash: string): string {
  const step = WIDTH / hash.length;
  return Array.from(hash, (digit, i) => {
    const size = ((parseInt(digit, 16) + 0.25) / 15.25) * HEIGHT;
    return `M${i * step + step / 2} ${((HEIGHT - size) / 2).toFixed(1)}v${size.toFixed(1)}`;
  }).join("");
}
