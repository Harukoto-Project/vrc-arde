// VRChatのログから、今いるインスタンスと自分の表示名を読む
import { readdir, readFile, stat } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";

const LOG_DIR = join(process.env.USERPROFILE ?? homedir(), "AppData", "LocalLow", "VRChat", "VRChat");

export function parseLog(text) {
  let instance = null;
  let name = "";
  for (const [, joined, left, local] of text.matchAll(
    /\[Behaviour\] (?:Joining (wrld_\S+)|(OnLeftRoom)|Initialized PlayerAPI "(.*)" is local)/g,
  )) {
    if (joined) instance = joined;
    else if (left) instance = null;
    else name = local;
  }
  return { instance, name };
}

export async function currentRoom() {
  const files = (await readdir(LOG_DIR)).filter((file) => /^output_log_.*\.txt$/.test(file));
  const dated = await Promise.all(
    files.map(async (file) => ({ file, at: (await stat(join(LOG_DIR, file))).mtimeMs })),
  );
  const latest = dated.sort((a, b) => b.at - a.at)[0];
  if (!latest) return { instance: null, name: "" };
  return parseLog(await readFile(join(LOG_DIR, latest.file), "utf8"));
}
