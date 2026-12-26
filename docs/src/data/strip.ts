// What `earbeat live --seconds 26` printed, with simulated AirPods so that nobody's heart rate is published.
export const command = "earbeat live --seconds 26";
export const messages = ["Connecting to your AirPods.", "Warming up. Keep the AirPods in your ears."];
const start = [8, 45, 14];
const values = [124, 123, 121, 118, 116, 113, 109, 106, 104, 101, 99, 98, 96, 95, 93, 92, 92, 91];

export const readings = values.map((bpm, index) => ({
  bpm,
  time: [start[0], start[1], start[2] + index].map((part) => String(part).padStart(2, "0")).join(":")
}));
