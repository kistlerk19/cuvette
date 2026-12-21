/** Distance between two ridges. Everything else in the drawing follows from it. */
const PITCH = 40;

/** Radius of the line the ridges wrap around. It bends, as real ones do. */
const BEND = 46 * PITCH;

/** The end of the finger: ridges stop where they leave this circle. */
const PAD = { x: 0.9 * PITCH, y: 2.2 * PITCH, radius: 14.6 * PITCH };

export const VIEW = "-508 -494 1008 1186";
export const TILT = "rotate(7)";

/** Which of four people held the evidence when each record was made. */
export const HOLDERS = [0, 0, 1, 1, 1, 2, 2, 3, 3, 3, 0, 0];

/** Every leg is an arc about the same centre, so neighbours never touch. */
function leg(radius: number): string {
  let x = 0;
  let y = 0;
  for (let turn = 0; Math.hypot(x - PAD.x, y - PAD.y) < PAD.radius; turn += 0.002) {
    x = BEND - radius * Math.cos(turn);
    y = radius * Math.sin(turn);
  }
  return `${x.toFixed(1)} ${y.toFixed(1)}`;
}

/** The line at the core. */
export const EVIDENCE = `M0 0A${BEND} ${BEND} 0 0 0 ${leg(BEND)}`;

/** Up one side of the finger, around the core and down the other side. */
export function ridge(seq: number): string {
  const r = (seq + 1) * PITCH;
  const [left, right] = [BEND + r, BEND - r];
  return `M${leg(left)}A${left} ${left} 0 0 1 ${-r} 0A${r} ${r} 0 0 1 ${r} 0A${right} ${right} 0 0 0 ${leg(right)}`;
}

/**
 * Where a ridge breaks: one stroke per byte of the record's hash, and a dot for low
 * bytes. Every list has the same length, so the browser can morph one into another.
 */
export function breaks(hash: string): string {
  return Array.from({ length: hash.length / 2 }, (_, i) => {
    const byte = parseInt(hash.slice(i * 2, i * 2 + 2), 16);
    return `${byte < 44 ? 0 : Math.round(PITCH * (0.8 + byte / 46))} ${PITCH * 0.98}`;
  }).join(" ");
}
