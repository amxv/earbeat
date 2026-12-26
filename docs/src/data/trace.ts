// The chart on the landing page: a made-up minute of heart rate, one reading a second. It ends where it
// starts, so it can loop, and stays at two digits, so the number doesn't change width. The chart is CSS only, and animates nothing but transforms.
export const loop = 60;
/** Readings visible at once. */
export const shown = 30;
export const low = 60;
export const high = 110;

const turn = (2 * Math.PI) / loop;
const values = Array.from({ length: loop }, (_, i) =>
  Math.round(81 + 11 * Math.sin(turn * i - 2) + 5 * Math.sin(2 * turn * i) + 1.6 * Math.sin(7 * turn * i))
);

/** Height in the chart, in percent from the top. */
export const down = (bpm: number) => Math.round((1000 * (high - bpm)) / (high - low)) / 10;

export const points = Array.from({ length: loop + shown + 1 }, (_, i) => `${i},${down(values[i % loop])}`).join(" ");

/** The readings in the order they pass the pen, which starts at the right edge. */
export const atPen = Array.from({ length: loop + 1 }, (_, i) => values[(shown + i) % loop]);

/** Keeps the pen on the line. */
export const penFrames =
  "@keyframes pen{" +
  atPen.map((bpm, i) => `${Math.round((10000 * i) / loop) / 100}%{transform:translateY(${down(bpm)}%)}`).join("") +
  "}";
