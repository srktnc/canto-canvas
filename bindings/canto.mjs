import { spawnSync } from "node:child_process";

export function request(data, executable = process.env.CANTO_BRIDGE ?? "canto-bridge") {
  const result = spawnSync(executable, [], {
    input: JSON.stringify(data),
    encoding: "utf8",
    maxBuffer: 128 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(result.stderr || "Canto process failed");
  return JSON.parse(result.stdout);
}
