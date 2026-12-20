import { spawn } from "node:child_process";

const children = [
  spawn(process.execPath, ["--watch", "server/index.ts"], { stdio: "inherit" }),
  spawn("npx", ["vite"], { stdio: "inherit" }),
];

const shutdown = (code = 0) => {
  children.forEach((child) => {
    if (!child.killed) child.kill("SIGTERM");
  });
  process.exit(code);
};

children.forEach((child) => {
  child.on("exit", (code) => {
    if (code !== null && code !== 0) shutdown(code);
  });
});

process.on("SIGINT", () => shutdown(0));
process.on("SIGTERM", () => shutdown(0));
