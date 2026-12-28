import { readFileSync } from "node:fs";
import { gameStore } from "./game-store.mjs";

// Gives each new member one greeting, even if they leave and rejoin, and stays quiet when many join at once.
export function welcome(file, now = Date.now) {
  const store = gameStore(file);
  let recent = [];
  return user => {
    const { greeted = [] } = store.read();
    recent = recent.filter(time => now() - time < 60_000);
    if (greeted.includes(user) || recent.length >= 5) return null;
    recent.push(now());
    store.save({ greeted: [...greeted, user] });
    return readFileSync(new URL("welcome.md", import.meta.url), "utf8").trim().replaceAll("{member}", `<@${user}>`);
  };
}
