import { readFileSync, renameSync, writeFileSync } from "node:fs";

export function gameStore(file) {
  let state;

  function read() {
    if (!state) {
      try {
        state = JSON.parse(readFileSync(file, "utf8"));
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
        state = {};
      }
    }
    return state;
  }

  function save(next = state) {
    try {
      writeFileSync(`${file}.tmp`, JSON.stringify(next), { mode: 0o600 });
      renameSync(`${file}.tmp`, file);
      state = next;
    } catch (error) {
      state = undefined;
      throw error;
    }
  }

  return { read, save };
}
