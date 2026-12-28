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

// Execute one ordered sequence with shared state in one isolated process.
export function session(commands, executable = process.env.CANTO_BRIDGE ?? "canto-bridge") {
  if (!Array.isArray(commands)) throw new TypeError("expected an array of commands");
  if (!commands.length) return [];
  const result = spawnSync(executable, ["--session"], {
    input: commands.map(command => JSON.stringify(command)).join("\n") + "\n",
    encoding: "utf8",
    maxBuffer: 128 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(result.stderr || "Canto session failed");
  const replies = result.stdout.trimEnd().split("\n").map(line => JSON.parse(line));
  if (replies.length !== commands.length) throw new Error("missing session response");
  return replies;
}
